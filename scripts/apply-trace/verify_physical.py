#!/usr/bin/env python3
"""Read-only bounded verification of a strict snapshot's physical file parts.

This proves recorded hashes/blobs and inventories agree, not native provenance
or SQL semantics. Every referenced full payload is streamed, never joined.
"""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import re

from blobstore import verify_entry

HEADER = ['FileName', 'FileName_utf16', 'PartNo', 'Creation', 'Modified',
          'Attributes', 'DataSize', 'BinaryData_is_null', 'stored', 'sha256', 'blob', 'header_types', 'row_sha256']
SHA = re.compile(r'[0-9a-f]{64}\Z')


def row_digest(row):
    types = row['header_types'].split(',')
    if len(types) != 4:
        raise ValueError('invalid physical header type inventory')
    typed = []
    for kind, key in zip(types, ('Creation', 'Modified', 'Attributes', 'DataSize')):
        value = row[key].replace('\\\\', '\\')
        if kind not in ('null', 'System.DBNull', 'System.DateTime', 'System.Byte', 'System.SByte',
                        'System.Int16', 'System.UInt16', 'System.Int32', 'System.UInt32', 'System.Int64', 'System.UInt64'):
            raise ValueError('unsupported physical header type')
        if kind in ('null', 'System.DBNull') and value != '\\N':
            raise ValueError('invalid NULL physical header')
        typed.append(f'{kind}:{len(value)}:{value}')
    canonical = (f"file:{row['FileName_utf16']}|part:{row['PartNo']}|" + '|'.join(typed) +
                 f"|null:{'True' if row['BinaryData_is_null'] == '1' else 'False'}|length:{row['stored']}|sha:{row['sha256']}")
    return hashlib.sha256(canonical.encode('utf-8')).hexdigest()


def bounded_lines(stream):
    while True:
        line = stream.readline(1024 * 1024 + 1)
        if len(line) > 1024 * 1024:
            raise ValueError('physical TSV line exceeds 1 MiB')
        if not line:
            return
        yield line


def file_table_inventory(meta, columns_path):
    """Validate the complete strict file-layout inventory without reading blobs."""
    if not isinstance(meta, dict) or meta.get('strict_physical') is not True or meta.get('physical_format') != 'file-parts-v1':
        raise ValueError('complete strict physical snapshot required')
    tables = meta.get('physical_tables')
    if not isinstance(tables, dict) or len(tables) > 10000:
        raise ValueError('bounded physical table inventory required')
    columns = {}
    with Path(columns_path).open(encoding='utf-8-sig', newline='') as stream:
        for row in csv.DictReader(bounded_lines(stream), delimiter='\t'):
            if row['column'] not in ('FileName', 'PartNo', 'BinaryData'):
                continue
            columns.setdefault((row['schema'], row['table']), set()).add(row['column'])
            if len(columns) > 10000:
                raise ValueError('file-layout column inventory exceeds bound')
    file_keys = {key for key, names in columns.items() if {'FileName', 'PartNo', 'BinaryData'} <= names}
    # The discriminator discovers candidates; it must not define their complete
    # layout. Re-read all column rows for those candidates, including unknown
    # and duplicate names, without accumulating generic-table column metadata.
    known = {'FileName', 'PartNo', 'Creation', 'Modified', 'Attributes', 'DataSize', 'BinaryData'}
    complete_columns = {key: [] for key in file_keys}
    with Path(columns_path).open(encoding='utf-8-sig', newline='') as stream:
        for row in csv.DictReader(bounded_lines(stream), delimiter='\t'):
            key = (row['schema'], row['table'])
            if key in complete_columns:
                if row['column'] not in known or row['column'] in complete_columns[key]:
                    raise ValueError('file layout requires exactly the seven distinct known columns')
                complete_columns[key].append(row['column'])
                if len(complete_columns[key]) > 7:
                    raise ValueError('file layout requires exactly the seven distinct known columns')
    for names in complete_columns.values():
        if len(names) != 7 or set(names) != known:
            raise ValueError('file layout requires exactly the seven distinct known columns')
    file_tables = [name for _, name in file_keys]
    if len(file_tables) != len(set(file_tables)) or set(file_tables) != set(tables):
        raise ValueError('physical table inventory disagrees with complete columns')
    for name, counters in tables.items():
        if not isinstance(name, str) or '/' in name or '\\' in name or name in ('.', '..'):
            raise ValueError('invalid physical table path')
        if not isinstance(counters, dict):
            raise ValueError('physical counters must be an object')
        if any(type(counters.get(key)) is not int or counters[key] < 0
               for key in ('rows', 'files', 'payload_bytes')):
            raise ValueError('invalid physical counters')
    return tables


def verify_snapshot(root):
    root = Path(root).resolve()
    if (root / 'incomplete.json').exists():
        raise ValueError('snapshot is incomplete')
    with (root / 'meta.json').open('rb') as stream:
        raw = stream.read(1024 * 1024 + 1)
    if len(raw) > 1024 * 1024:
        raise ValueError('metadata exceeds 1 MiB')
    meta = json.loads(raw)
    if not isinstance(meta, dict):
        raise ValueError('snapshot metadata must be an object')
    if meta.get('strict_physical') is not True or meta.get('physical_format') != 'file-parts-v1':
        raise ValueError('complete strict physical snapshot required')
    tables = file_table_inventory(meta, root/'columns.tsv')
    required, total_rows, total_bytes = {}, 0, 0
    for name, expected in tables.items():
        path = root / 'physical' / (name + '.tsv')
        if '/' in name or '\\' in name or name in ('.', '..') or not path.resolve().is_relative_to(root):
            raise ValueError('invalid physical table path')
        if not isinstance(expected, dict):
            raise ValueError('physical counters must be an object')
        counts = {key: expected.get(key) for key in ('rows', 'files', 'payload_bytes')}
        if any(type(value) is not int or value < 0 for value in counts.values()):
            raise ValueError('invalid physical counters')
        rows = files = payload = 0
        previous, part = None, 0
        with path.open(encoding='utf-8-sig', newline='') as stream:
            reader = csv.DictReader(bounded_lines(stream), delimiter='\t')
            if reader.fieldnames != HEADER:
                raise ValueError('unexpected physical column inventory')
            for row in reader:
                if None in row or any(value is None for value in row.values()):
                    raise ValueError('incomplete physical row')
                identity = bytes.fromhex(row['FileName_utf16'])
                identity.decode('utf-16-le', errors='surrogatepass')
                if identity != previous:
                    if previous is not None and identity <= previous:
                        raise ValueError('duplicate or unordered physical file identity')
                    previous, part = identity, 0
                    files += 1
                if row['PartNo'] != str(part):
                    raise ValueError('duplicate or missing physical part')
                part += 1
                if not SHA.fullmatch(row['row_sha256']):
                    raise ValueError('invalid physical row hash')
                if row_digest(row) != row['row_sha256']:
                    raise ValueError('physical header/payload witness hash mismatch')
                length = int(row['stored'])
                if length < 0:
                    raise ValueError('negative payload length')
                if row['BinaryData_is_null'] == '1':
                    if length or row['sha256'] or row['blob'] != 'N':
                        raise ValueError('invalid NULL payload witness')
                elif row['BinaryData_is_null'] == '0':
                    sha = row['sha256']
                    if not SHA.fullmatch(sha) or row['blob'] != 'Y':
                        raise ValueError('required full payload is unavailable')
                    if sha in required and required[sha] != length:
                        raise ValueError('conflicting required payload size')
                    required[sha] = length
                else:
                    raise ValueError('unknown payload nullness')
                rows += 1
                payload += length
                if rows > counts['rows']:
                    raise ValueError('physical row count exceeds inventory')
        if (rows, files, payload) != (counts['rows'], counts['files'], counts['payload_bytes']):
            raise ValueError('physical table counters disagree')
        total_rows += rows
        total_bytes += payload
    index = {}
    if required:
        with (Path(meta['blob_store']) / 'index.tsv').open(encoding='utf-8') as stream:
            for line in bounded_lines(stream):
                fields = line.rstrip('\n').split('\t')
                if fields[0] not in required:
                    continue
                if len(fields) != 5:
                    raise ValueError('invalid required blob index entry')
                index[fields[0]] = (fields[1], *(int(value) for value in fields[2:]))
    for sha, length in required.items():
        if sha not in index:
            raise ValueError('required full payload is unavailable')
        verify_entry(meta['blob_store'], index[sha], sha, length)
    return dict(status='verified', physical_rows=total_rows, payload_bytes=total_bytes,
                unique_payloads_verified=len(required), semantic_acceptance='not_evaluated')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('snapshot', type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(verify_snapshot(args.snapshot), indent=2))
        return 0
    except (OSError, ValueError, EOFError, TypeError, KeyError, csv.Error) as error:
        print(json.dumps(dict(status='incomplete', error=str(error), semantic_acceptance='not_evaluated')))
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
