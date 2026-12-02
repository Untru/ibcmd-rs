"""Full diff CLI over sanitized strict file-layout and generic service fixtures."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_diff as fixtures  # noqa: E402
import verify_physical as physical  # noqa: E402

common = fixtures.common
FILE_COLUMNS = [('FileName', 'nvarchar(128)'), ('PartNo', 'int'), ('Creation', 'datetime2'),
                ('Modified', 'datetime2'), ('Attributes', 'int'), ('DataSize', 'int'), ('BinaryData', 'varbinary(max)')]


class StrictDiffCliTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='strict-diff-cli-', dir=os.environ.get('TMPDIR'))
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def pair(self, *, table='IbcmdStrictParts', payload_change=False, strict=True):
        store = fixtures.Store(str(self.root/'blobs'))
        before, after = self.root/'before', self.root/'after'
        for number, path in enumerate((before, after)):
            parts = [b'A'*200001, (b'C' if payload_change and number else b'B')*300004]
            logical = fixtures.file_row(store, 'multipart ', b''.join(parts))
            logical.update(parts='2', size='999', attributes='10', blob='Y')
            fixtures.write_snapshot(str(path), [(table, 'service', 2, number+1), ('Marker', 'service', 1, 1)],
                                    {table: FILE_COLUMNS, 'Marker': [('value', 'int')]}, {table: [logical]})
            generic = dict(key='row1', row_sha256=hashlib.sha256(str(number).encode()).hexdigest(),
                           summary='value='+str(number)+';')
            common.write_tsv(path/'rows/Marker.tsv', ['key', 'row_sha256', 'summary'], [generic])
            meta = json.loads((path/'meta.json').read_text(encoding='utf-8'))
            meta.update(service_tables=[table, 'Marker'], service_rows={table: 1, 'Marker': 1},
                        blob_store=str(self.root/'blobs'))
            if strict:
                rows = []
                for part, body in enumerate(parts):
                    row = dict(FileName='multipart ', FileName_utf16='multipart '.encode('utf-16-le').hex(),
                               PartNo=str(part), Creation='4026-01-01T00:00:00.0000000',
                               Modified='4026-01-01T00:00:00.0000000', Attributes=str(10 if part == 0 else 20+number),
                               DataSize=str(999 if part == 0 else 123), BinaryData_is_null='0', stored=str(len(body)),
                               sha256=store.add(body), blob='Y',
                               header_types='System.DateTime,System.DateTime,System.Int32,System.Int32')
                    row['row_sha256'] = physical.row_digest(row)
                    rows.append(row)
                (path/'physical').mkdir(exist_ok=True)
                common.write_tsv(path/'physical'/f'{table}.tsv', physical.HEADER, rows)
                meta.update(strict_physical=True, physical_format='file-parts-v1',
                            physical_tables={table: dict(rows=2, files=1, payload_bytes=sum(map(len, parts)))})
            (path/'meta.json').write_text(json.dumps(meta), encoding='utf-8')
        store.close()
        return before, after

    def run_cli(self, before, after, label='out'):
        out = self.root/label
        result = subprocess.run([sys.executable, '-B', str(Path(__file__).resolve().parents[1]/'diff.py'),
                                 '--before', str(before), '--after', str(after), '--out', str(out),
                                 '--max-diff-rows', '0'], capture_output=True, text=True, encoding='utf-8',
                                errors='replace', timeout=60, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        return result, out

    def metadata(self, path, change):
        meta = json.loads((path/'meta.json').read_text(encoding='utf-8'))
        change(meta)
        (path/'meta.json').write_text(json.dumps(meta), encoding='utf-8')

    def test_full_cli_retains_only_later_header_delta_and_generic_updates(self):
        before, after = self.pair()
        self.assertEqual((before/'rows/IbcmdStrictParts.tsv').read_bytes(), (after/'rows/IbcmdStrictParts.tsv').read_bytes())
        for path in (before, after):
            self.assertEqual(physical.verify_snapshot(path)['physical_rows'], 2)
        result, out = self.run_cli(before, after)
        self.assertEqual(result.returncode, 0, result.stderr)
        data = json.loads((out/'diff.json').read_text(encoding='utf-8'))
        self.assertTrue((out/'diff.md').is_file())
        self.assertEqual(data['service']['IbcmdStrictParts'], {'unchanged': 1})
        self.assertEqual(data['service']['Marker']['updated'], ['row1'])
        delta = data['physical']['IbcmdStrictParts']
        self.assertEqual((delta['inserted'], delta['deleted'], delta['unchanged']), ([], [], 1))
        self.assertEqual(delta['updated'], [dict(FileName_utf16='multipart '.encode('utf-16-le').hex(),
                                               PartNo='1', fields={'Attributes': ['20', '21']})])

    def test_full_cli_payload_change_uses_file_logical_dispatch(self):
        before, after = self.pair(payload_change=True)
        result, out = self.run_cli(before, after)
        self.assertEqual(result.returncode, 0, result.stderr)
        data = json.loads((out/'diff.json').read_text(encoding='utf-8'))
        self.assertEqual(data['service']['IbcmdStrictParts']['updated'], ['multipart '])
        self.assertIn('sha256', data['physical']['IbcmdStrictParts']['updated'][0]['fields'])

    def test_malformed_or_missing_strict_inventory_is_refused(self):
        for value in (None, [], {'IbcmdStrictParts': {'rows': False, 'files': 1, 'payload_bytes': 500005}}, {}):
            with self.subTest(value=value):
                root = self.root/str(len(list(self.root.iterdir())))
                root.mkdir(); original = self.root; self.root = root
                try:
                    before, after = self.pair()
                    self.metadata(after, lambda meta: meta.update(physical_tables=value))
                    result, out = self.run_cli(before, after)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn('physical', result.stderr.lower())
                    self.assertFalse((out/'diff.json').exists())
                finally:
                    self.root = original

    def test_mixed_strict_or_existing_layout_reclassification_is_refused(self):
        before, after = self.pair()
        self.metadata(after, lambda meta: meta.update(strict_physical=False))
        result, out = self.run_cli(before, after)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('two strict snapshots', result.stderr)
        self.assertFalse((out/'diff.json').exists())
        self.metadata(after, lambda meta: meta.update(strict_physical=True, physical_tables={}))
        rows = list(common.read_tsv(after/'columns.tsv'))
        common.write_tsv(after/'columns.tsv', ['schema', 'table', 'ord', 'column', 'type', 'nullable', 'identity', 'computed', 'computed_def', 'default_def', 'collation'],
                         [row for row in rows if row['table'] != 'IbcmdStrictParts'])
        result, out = self.run_cli(before, after, 'layout-out')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('incompatible strict file-table layout', result.stderr)
        self.assertFalse((out/'diff.json').exists())

    def test_invalid_strict_dispatch_metadata_or_logical_view_is_refused(self):
        changes = [lambda meta: meta.update(physical_format='unknown'),
                   lambda meta: meta.update(service_tables=['Marker']),
                   lambda meta: meta['service_tables'].append('IbcmdStrictParts'),
                   lambda meta: meta['service_rows'].update(IbcmdStrictParts=2)]
        for number, change in enumerate(changes):
            with self.subTest(number=number):
                nested = self.root/str(number)
                nested.mkdir(); original = self.root; self.root = nested
                try:
                    before, after = self.pair()
                    self.metadata(after, change)
                    result, out = self.run_cli(before, after)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertFalse((out/'diff.json').exists())
                finally:
                    self.root = original
        before, after = self.pair()
        logical = after/'rows/IbcmdStrictParts.tsv'
        good = logical.read_bytes()
        for number, bad in enumerate([good.replace(b'FileName\t', b'key\t', 1),
                                      good.splitlines(keepends=True)[0], good+good.splitlines(keepends=True)[1]]):
            with self.subTest(logical=number):
                logical.write_bytes(bad)
                result, out = self.run_cli(before, after, 'bad-logical-'+str(number))
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('strict file logical', result.stderr)
                self.assertFalse((out/'diff.json').exists())

    def test_created_and_dropped_file_table_are_supported(self):
        before, after = self.pair()
        table = 'IbcmdStrictParts'
        def remove(meta):
            meta['physical_tables'].pop(table)
            meta['service_tables'].remove(table)
            meta['service_rows'].pop(table)
        self.metadata(before, remove)
        for filename in ['tables.tsv', 'columns.tsv']:
            rows = list(common.read_tsv(before/filename))
            header = (before/filename).read_text(encoding='utf-8').splitlines()[0].split('\t')
            common.write_tsv(before/filename, header, [row for row in rows if row['table'] != table])
        (before/'rows'/f'{table}.tsv').rename(before/'retained-logical.tsv')
        (before/'physical'/f'{table}.tsv').rename(before/'retained-physical.tsv')
        for left, right, kind in [(before, after, 'inserted'), (after, before, 'deleted')]:
            result, out = self.run_cli(left, right, kind)
            self.assertEqual(result.returncode, 0, result.stderr)
            data = json.loads((out/'diff.json').read_text(encoding='utf-8'))
            self.assertEqual(data['service'][table][kind], ['multipart '])
            self.assertEqual(len(data['physical'][table][kind]), 2)
        (after/'rows'/f'{table}.tsv').rename(after/'retained-logical.tsv')
        result, out = self.run_cli(before, after, 'missing-created-logical')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('missing required physical file logical view', result.stderr)
        self.assertFalse((out/'diff.json').exists())

    def test_legacy_file_and_generic_classification_stays_compatible(self):
        before, after = self.pair(table='Config', strict=False, payload_change=True)
        result, out = self.run_cli(before, after)
        self.assertEqual(result.returncode, 0, result.stderr)
        data = json.loads((out/'diff.json').read_text(encoding='utf-8'))
        self.assertNotIn('physical', data)
        self.assertEqual(data['service']['Config']['updated'], ['multipart '])
        self.assertEqual(data['service']['Marker']['updated'], ['row1'])


if __name__ == '__main__':
    unittest.main()
