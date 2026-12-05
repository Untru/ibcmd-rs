"""Own-only retained large SpreadsheetDocument File cycle; dry-run by default.

Only generated sources and disposable File databases on F. No native platform
or SQL process is invoked. The expected edit is authored independently of every
export; the canonical body follows the admitted ordinary-row writer grammar.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET
import zlib

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location('custody', Path(__file__).with_name('own-retained-registry-sql.py'))
OWN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OWN)
SQL, LAB = OWN.SQL, OWN.LAB
require = SQL.require
REPO = Path(__file__).resolve().parent.parent
PROFILES = {'8.3.27.2214': 'empty-xml-8.3.27', '8.5.1.1529': 'empty-xml-8.5.1'}
NAME = 'CovModernSpreadsheetTemplate'
IDENTITY = '72ddf1cf-a0a8-5901-a9bd-b11683e64a56'
DESCRIPTOR = f'CommonTemplates/{NAME}.xml'
BODY = f'CommonTemplates/{NAME}/Ext/Template.xml'
MD = '{http://v8.1c.ru/8.3/MDClasses}'
MXL = '{http://v8.1c.ru/8.2/data/spreadsheet}'
CORE = '{http://v8.1c.ru/8.1/data/core}'
ROWS, CELL_SIZE = 4500, 2048
LEGACY_BYTES = 8 * 1024**2
PEAK = 2 * SQL.GIB
PREVIOUS = 'Previous cell'
PALETTE_NS = b'xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette"'
LANGUAGE_WIRE = b'{"ru","ru",0,1,"ru","Russian","Russian",0}'
MOXCEL_PREFIX = b'MOXCEL\0\x08\0\x01\0\x0c\0\xef\xbb\xbf{8,1,12,\r\n' + LANGUAGE_WIRE + b',\r\n'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def document(edited, rows=ROWS, cell_size=CELL_SIZE, palette=False):
    # The same shape as authored_spreadsheet_patch_crosses_legacy_eight_mib_limit,
    # with the exporter-owned vgRows:0 made explicit in both source versions.
    lines = ['\ufeff<?xml version="1.0" encoding="UTF-8"?>',
             '<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">',
             '\t<languageSettings>', '\t\t<currentLanguage>ru</currentLanguage>',
             '\t\t<defaultLanguage>ru</defaultLanguage>', '\t\t<languageInfo>',
             '\t\t\t<id>ru</id>', '\t\t\t<code>Russian</code>',
             '\t\t\t<description>Russian</description>', '\t\t</languageInfo>',
             '\t</languageSettings>', '\t<columns>', '\t\t<size>1</size>', '\t</columns>']
    if palette:
        # The independent 1529 native spreadsheet fixture declares this at
        # the root even without a palette-valued cell or format.
        lines[1] = lines[1].replace(' xmlns:style=', ' ' + PALETTE_NS.decode('ascii') + ' xmlns:style=', 1)
    cell = 'x' * cell_size
    for index in range(rows):
        value = cell if edited or index else PREVIOUS
        lines.extend(['\t<rowsItem>', f'\t\t<index>{index}</index>', '\t\t<row>', '\t\t\t<c>',
                      '\t\t\t\t<c>', '\t\t\t\t\t<f>0</f>', '\t\t\t\t\t<tl>',
                      '\t\t\t\t\t\t<v8:item>', '\t\t\t\t\t\t\t<v8:lang>ru</v8:lang>',
                      f'\t\t\t\t\t\t\t<v8:content>{value}</v8:content>', '\t\t\t\t\t\t</v8:item>',
                      '\t\t\t\t\t</tl>', '\t\t\t\t</c>', '\t\t\t</c>', '\t\t</row>', '\t</rowsItem>'])
    lines.extend(['\t<defaultFormatIndex>1</defaultFormatIndex>', '\t<vgRows>0</vgRows>',
                  '\t<format>', '\t\t<width>72</width>', '\t</format>', '</document>'])
    return '\r\n'.join(lines).encode('utf8')


def xml_tree(data):
    try:
        # No comments, processing instructions or unclassified extensions can
        # disappear in a one-way comparison. Only layout whitespace is ignored.
        declaration = rb'(?:\xef\xbb\xbf)?<\?xml\s+version\s*=\s*(["\'])1\.0\1\s+encoding\s*=\s*(["\'])(?i:UTF-8)\2\s*\?>'
        require(re.match(declaration, data) is not None and b'<!' not in data and data.count(b'<?') == 1,
                'missing UTF-8 XML declaration or unsupported XML markup')
        return ET.fromstring(data)
    except ET.ParseError as error:
        raise RuntimeError('invalid spreadsheet XML') from error


def same_node(actual, expected, path='document'):
    require((actual.tag, actual.attrib, len(actual)) == (expected.tag, expected.attrib, len(expected)),
            f'{path}: XML shape differs')
    if len(expected):
        require(not (actual.text or '').strip() and not (expected.text or '').strip(), f'{path}: unexpected mixed text')
    else:
        require(actual.text == expected.text, f'{path}: text differs')
    require(not (actual.tail or '').strip() and not (expected.tail or '').strip(), f'{path}: unexpected tail')
    for index, (child, wanted) in enumerate(zip(actual, expected)):
        same_node(child, wanted, f'{path}/{wanted.tag.split("}")[-1]}[{index}]')


def verify_document(data, edited, rows=ROWS, cell_size=CELL_SIZE, palette=False):
    # Symmetric structural equality, exact leaf text, namespaces, attributes,
    # child order and count. The independent writer grammar admits no extra
    # fields or omitted rows. Representation is not learned from roundtrip.
    expected = document(edited, rows, cell_size, palette)
    root = re.search(rb'<document\s[^>]*>', data)
    require(root is not None and (PALETTE_NS in root.group()) == palette,
            'profile-specific root palette namespace differs')
    actual = xml_tree(data)
    same_node(actual, xml_tree(expected))
    items = actual.findall(MXL + 'rowsItem')
    sizes = [len(item.find(f'{MXL}row/{MXL}c/{MXL}c/{MXL}tl/{CORE}item/{CORE}content').text.encode('utf8'))
             for item in items]
    return {'rows': len(items), 'text_bytes': sum(sizes), 'xml_bytes': len(data),
            'xml_sha256': digest(data), 'canonical_sha256': digest(expected),
            'comparison': 'complete XML semantic equality; byte agreement reported separately',
            'exact_canonical_bytes': data == expected}


def verify_sources(actual, expected, edited, rows=ROWS, cell_size=CELL_SIZE):
    require(set(actual) == set(expected), 'source file inventory differs')
    for name, data in expected.items():
        if name != BODY:
            require(actual[name] == data, f'unrelated source differs: {name}')
    result = verify_document(actual[BODY], edited, rows, cell_size, PALETTE_NS in expected[BODY])
    result['unrelated_sha256'] = {name: digest(data) for name, data in expected.items() if name != BODY}
    return result


def inflate_complete(packed, maximum):
    try:
        decoder = zlib.decompressobj(-15)
        plain = decoder.decompress(packed, maximum + 1)
        require(len(plain) <= maximum and decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail,
                'incomplete, concatenated or oversized fixture DEFLATE')
        return plain
    except zlib.error as error:
        raise RuntimeError('invalid DEFLATE') from error


def verify_raw(packed, edited):
    # 16 MiB is a check on this deterministic test fixture only, not a
    # production body cap. The wire tuple is schema-owned for fresh imports.
    plain = inflate_complete(packed, 16 * 1024**2)
    require(len(plain) > LEGACY_BYTES and plain.startswith(MOXCEL_PREFIX), 'missing large admitted MOXCEL or language tuple')
    require(plain.count(b'x' * CELL_SIZE) == (ROWS if edited else ROWS - 1), 'raw ordinary cells differ')
    require(plain.count(PREVIOUS.encode()) == (0 if edited else 1), 'raw edited cell differs')
    return {'compressed_bytes': len(packed), 'plain_bytes': len(plain), 'compressed_sha256': digest(packed),
            'plain_sha256': digest(plain), 'language_tuple_sha256': digest(LANGUAGE_WIRE)}


def verify_owner_descriptor(packed):
    # Independent authored descriptor: CommonResourceDescriptor + Header
    # to_common_brace, and schema TEMPLATE_TYPES (SpreadsheetDocument=0).
    # Both exact-profile pinned XML descriptors have empty synonym/comment.
    plain = inflate_complete(packed, 64 * 1024)
    try:
        text = plain.decode('utf-8-sig')
    except UnicodeDecodeError as error:
        raise RuntimeError('raw owner descriptor is not UTF-8') from error
    nil = '00000000-0000-0000-0000-000000000000'
    header = f'{{3,{{1,0,{IDENTITY}}},"{NAME}",{{0}},"",0,0,{nil},0}}'
    expected = f'{{1,{{4,{header},0}},0}}'
    tokens = re.findall(r'"[^"]*"|[{},]|[^"{},]+', expected)
    ws = r'[ \t\r\n]*'
    grammar = ws + ws.join(re.escape(token) for token in tokens) + ws
    require(re.fullmatch(grammar, text) is not None, 'raw CommonTemplate descriptor identity or shape differs')
    return {'identity': IDENTITY, 'name': NAME, 'template_type': 'SpreadsheetDocument',
            'compressed_bytes': len(packed), 'plain_bytes': len(plain),
            'compressed_sha256': digest(packed), 'plain_sha256': digest(plain)}


def expected_raw_names(filename):
    require(filename in ('versions', IDENTITY + '.0'), 'unexpected selected raw request')
    return {'versions'} if filename == 'versions' else {IDENTITY, IDENTITY + '.0'}


def verify_raw_manifest(data, filename, read_payload):
    """Check the exact selected File reader's logical-row closure.

    --file-name <uuid>.0 expands to its owning descriptor as well as the
    body. File's OfflineRows assembles each physical row before returning
    BinaryConfigRow, with part_no 0 and the complete payload's length.
    No other metadata is in this compact fixture's selected closure.
    """
    expected = expected_raw_names(filename)
    require(isinstance(data, dict) and data.get('subprocess_journal') == [], 'unexpected subprocess in File row read')
    tables = data.get('tables')
    require(isinstance(tables, list) and len(tables) == 1 and isinstance(tables[0], dict) and tables[0].get('table') == 'Config',
            'unexpected raw table census')
    rows = tables[0].get('rows')
    require(isinstance(rows, list) and len(rows) == len(expected), 'unexpected selected raw row census')
    payloads = {}
    for row in rows:
        require(isinstance(row, dict), 'invalid raw row manifest')
        name = row.get('file_name')
        require(isinstance(name, str) and name in expected and name not in payloads, 'unknown or duplicate selected raw identity')
        relative = f'Config/{name}__part0.bin'
        require(type(row.get('part_no')) is int and row['part_no'] == 0 and row.get('binary_path') == relative,
                'raw row part or binary path differs')
        payload = read_payload(relative)
        require(type(row.get('data_size')) is int and type(row.get('binary_bytes')) is int and
                len(payload) > 0 and len(payload) == row['data_size'] == row['binary_bytes'], 'raw row length differs')
        payloads[name] = payload
    require(set(payloads) == expected, 'selected raw row closure differs')
    return payloads


def authored_source(fixtures, profile, edited):
    scaffold = REPO / 'tests/fixtures/file-infobase' / PROFILES[profile]
    root = (scaffold / 'Configuration.xml').read_bytes()
    marker = b'\t\t</ChildObjects>'
    require(root.count(marker) == 1, 'unexpected scaffold child list')
    root = root.replace(marker, f'\t\t\t<CommonTemplate>{NAME}</CommonTemplate>\r\n'.encode() + marker)
    descriptor = (fixtures / 'coverage' / profile / 'combined/native' / DESCRIPTOR).read_bytes()
    node = ET.fromstring(descriptor).find(MD + 'CommonTemplate')
    require(node is not None and node.get('uuid') == IDENTITY and node.findtext(f'{MD}Properties/{MD}Name') == NAME
            and node.findtext(f'{MD}Properties/{MD}TemplateType') == 'SpreadsheetDocument', 'fixture descriptor differs')
    return {'Configuration.xml': root, 'Languages/Русский.xml': (scaffold / 'Languages/Русский.xml').read_bytes(),
            DESCRIPTOR: descriptor, BODY: document(edited, palette=profile == '8.5.1.1529')}


def expected_ids(source):
    root = ET.fromstring(source['Configuration.xml']).find(MD + 'Configuration')
    language = ET.fromstring(source['Languages/Русский.xml']).find(MD + 'Language')
    # ConfigDumpInfo's writer emits all four stored entries top-level with
    # configVersion (not a nested, unversioned child). The .0 body is a
    # separate stored source-asset version, like its descriptor.
    return {'Configuration.' + root.findtext(f'{MD}Properties/{MD}Name'): (root.get('uuid'), None, True),
            'Language.Русский': (language.get('uuid'), None, True),
            f'CommonTemplate.{NAME}': (IDENTITY, None, True),
            f'CommonTemplate.{NAME}.Template': (IDENTITY + '.0', None, True)}


def parse_versions(plain):
    """Exact flat own-compiled main versions grammar for this four-row source.

    The compiler emits the complete counted list. No uncounted native
    historical tail, unquoted name, unknown UUID syntax or trailing text
    is admitted by this intentionally narrow fixture witness.
    """
    try:
        text = plain.decode('utf-8-sig')
    except UnicodeDecodeError as error:
        raise RuntimeError('invalid versions UTF-8') from error
    head = re.match(r'\s*\{\s*1\s*,\s*(\d+)\s*,', text)
    require(head is not None, 'invalid versions header')
    count, offset, result = int(head[1]), head.end(), {}
    pair = re.compile(r'\s*"([a-zA-Z0-9.\-]*)"\s*,\s*([0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12})\s*([,}])')
    require(1 <= count <= 8, 'unexpected fixture versions count')
    for index in range(count):
        match = pair.match(text, offset)
        require(match is not None, 'invalid versions pair')
        name, version, delimiter = match.groups()
        require((name == '') == (index == 0) and name.lower() not in result, 'invalid or duplicate versions entry')
        require(delimiter == ('}' if index + 1 == count else ','), 'versions count disagrees with pairs')
        generation = uuid.UUID(version)
        require(generation.int != 0, 'nil own-compiled generation')
        result[name.lower()] = generation.bytes_le.hex() + '00000000'
        offset = match.end()
    require(not text[offset:].strip(), 'trailing versions text')
    services = {'', 'root', 'version', 'versions'}
    require(services <= set(result), 'missing own-compiled versions service entry')
    return {key: value for key, value in result.items() if key not in services}


def bind_cdi(ids, versions, expected, stored):
    require(ids == expected, 'complete metadata identity/parent/version-presence differs')
    require(set(versions) == set(expected) and set(stored) == {value[0].lower() for value in expected.values()},
            'independent metadata or stored versions census differs')
    require(all(versions[name] == stored[identity.lower()] and versions[name] is not None
                for name, (identity, _, _) in expected.items()), 'CDI differs from stored row generations')


def verify_version_delta(old, changed):
    key = f'CommonTemplate.{NAME}.Template'
    require(set(old) == set(changed) and key in old and old[key] != changed[key] and changed[key] is not None,
            'retained body generation did not advance')
    require(all(old[name] == changed[name] for name in old if name != key), 'unrelated metadata generation changed')


def require_absent(path):
    # lstat sees a dangling symlink/reparse point: exists() would not.
    try:
        path.lstat()
    except FileNotFoundError:
        return
    raise RuntimeError(f'target is not absent: {path}')


def bind_direct(path, parent, directory=False, saved=None):
    require(OWN.path_identity(path.parent) == parent, 'owned parent identity changed')
    identity = OWN.path_identity(path)
    require(identity[0].parent == parent[0] and (path.is_dir() if directory else path.is_file()), 'unowned or wrong-kind direct child')
    require(saved is None or saved == identity, 'saved child identity changed')
    return identity


def bind_raw_artifacts(output, output_identity, filename, manifest_identity):
    """Bind the actual root and Config directory, not only manifest claims."""
    require(OWN.path_identity(output) == output_identity, 'raw output identity changed')
    manifest, table = output / 'manifest.json', output / 'Config'
    require(set(output.iterdir()) == {manifest, table}, 'unexpected actual raw output root artifacts')
    bind_direct(manifest, output_identity, saved=manifest_identity)
    table_identity = bind_direct(table, output_identity, directory=True)
    paths = {table / f'{name}__part0.bin' for name in expected_raw_names(filename)}
    require(set(table.iterdir()) == paths, 'actual selected Config file census differs')
    files = {f'Config/{path.name}': bind_direct(path, table_identity) for path in paths}
    bind_direct(table, output_identity, directory=True, saved=table_identity)
    require(OWN.path_identity(output) == output_identity, 'raw output identity changed during census')
    return table_identity, files


def verify_registered(work, work_identity, dirs, files, pending):
    """Recheck every claimed identity; never re-adopt a changed path.

    Pending paths were proven absent (or rejected there), not created and
    bound successfully. Any pending occupant blocks whole-case deletion.
    """
    for path, saved in dirs.items():
        bind_direct(path, work_identity, directory=True, saved=saved)
    for path, saved in files.items():
        parent = work_identity if path.parent == work else dirs[path.parent]
        bind_direct(path, parent, saved=saved)
    for path in pending:
        require_absent(path)
    direct = set(dirs) | {path for path in files if path.parent == work}
    require(set(work.iterdir()) == direct, 'unexpected unregistered direct child; retain case untouched')


def write_tree(folder, tree):
    folder.mkdir()
    for name, data in tree.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def read_tree(folder, saved):
    require(OWN.path_identity(folder) == saved, 'owned source tree identity changed')
    tree = {}
    pending = [folder]
    while pending:
        path = pending.pop()
        resolved = OWN.path_identity(path)[0]
        require(resolved == saved[0] or resolved.is_relative_to(saved[0]), 'source escaped owned export')
        if path.is_dir():
            pending.extend(path.iterdir())
        else:
            tree[path.relative_to(folder).as_posix()] = path.read_bytes()
    require(OWN.path_identity(folder) == saved, 'owned source tree identity changed during read')
    return tree


def own_env():
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    return env


def run_case(args, root, root_identity, profile, manifest, old, changed):
    require(shutil.disk_usage(LAB).free >= SQL.RESERVE + PEAK, 'insufficient per-case reserve')
    work = root / ('file-' + profile)
    identity, created = None, False
    dirs, files, pending = {}, {}, set()
    case = {'profile': profile, 'owned_work': str(work), 'success': False, 'steps': [], 'proofs': {}, 'native_invocations': 0}
    manifest['cases'].append(case)
    save = lambda: SQL.save(root / 'manifest.json', manifest)
    save()
    env = own_env()
    tmp = work / 'tmp'
    env.update(TEMP=str(tmp), TMP=str(tmp))

    def expect_new(path):
        require(path not in dirs and path not in files and path not in pending, 'path already registered')
        pending.add(path)  # Record even a refused occupant; never delete it.
        require_absent(path)

    def remember_dir(path):
        require(path in pending, 'unplanned directory creation')
        dirs[path] = bind_direct(path, identity, directory=True)
        pending.remove(path)

    def check_dir(path):
        require(path in dirs, 'unregistered owned directory')
        return bind_direct(path, identity, directory=True, saved=dirs[path])

    def parent_of(path):
        return identity if path.parent == work else check_dir(path.parent)

    def remember_file(path, own_mutation=False):
        require(path in pending or (own_mutation and path in files), 'unplanned file output or rebind')
        files[path] = bind_direct(path, parent_of(path))
        pending.discard(path)

    def check_file(path):
        require(path in files, 'unregistered owned file')
        return bind_direct(path, parent_of(path), saved=files[path])

    def check_custody():
        require(OWN.path_identity(work) == identity and OWN.path_identity(root) == root_identity, 'owned case identity changed')
        verify_registered(work, identity, dirs, files, pending)

    def call(label, command):
        require(OWN.path_identity(work) == identity and OWN.path_identity(root) == root_identity, 'owned case identity changed')
        check_dir(tmp)
        check_dir(work / 'data')
        require(shutil.disk_usage(LAB).free >= SQL.RESERVE, 'lab reserve exhausted')
        require(SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'sealed binary changed')
        check_custody()
        proc = subprocess.run([str(args.binary), *map(str, command)], cwd=work, env=env, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=300, creationflags=subprocess.CREATE_NO_WINDOW)
        case['steps'].append({'label': label, 'exit': proc.returncode,
                              'stdout_sha256': digest(proc.stdout), 'stderr_sha256': digest(proc.stderr)})
        if proc.returncode:
            case['failure_stderr'] = proc.stderr.decode('utf8', 'replace')[:4000]
        save()
        print(profile, label, proc.returncode, flush=True)
        require(proc.returncode == 0, label + ' refused')
        check_dir(tmp)
        check_dir(work / 'data')

    def target(database, creating=False):
        require(database.name in ('db', 'restored'), 'unowned File target')
        check_dir(database)
        file = database / '1Cv8.1CD'
        if creating:
            require_absent(file)
        else:
            check_file(file)
        return file

    def image(database):
        file = target(database)
        image_identity = check_file(file)
        sha = SQL.fixture.sha(file)
        check_file(file)
        return image_identity, sha

    def config(label, database, command, *arguments, mutation=False):
        creating = command == ['create']
        if creating:
            require(mutation, 'create must register owned image mutation')
            check_dir(database)
            expect_new(database / '1Cv8.1CD')
        file = target(database, creating=creating)
        backup = database / '1Cv8.1CD.ibcmd-rs.bak'
        if mutation and backup not in files and backup not in pending:
            expect_new(backup)
        # call rechecks every saved/pending path immediately before launch.
        # Rebind an image only after an explicitly authorized successful
        # creating/importing/applying operation, never a read or the no-op.
        call(label, ['infobase', *command, '--db-path=' + str(database), '--platform=' + profile,
                     '--data=' + str(work / 'data'), *arguments])
        if mutation:
            remember_file(file, own_mutation=True)
            try:
                backup.lstat()
            except FileNotFoundError:
                require(backup in pending, 'successful mutation removed previously registered backup')
            else:
                remember_file(backup, own_mutation=True)
        target(database)

    def import_source(label, database, folder, expected):
        require(read_tree(folder, check_dir(folder)) == expected, 'authored import source changed')
        config(label, database, ['config', 'import'], folder, mutation=True)

    def check_export(label, database, source, edited):
        unchanged = image(database)
        output = work / label
        expect_new(output)
        config(label, database, ['config', 'export'], output)
        remember_dir(output)
        actual = read_tree(output, dirs[output])
        require('ConfigDumpInfo.xml' in actual, 'ConfigDumpInfo missing')
        info = actual.pop('ConfigDumpInfo.xml')
        require(all(not (node.text or '').strip() and not (node.tail or '').strip() for node in xml_tree(info).iter()),
                'unexpected CDI text')
        ids, versions = OWN.dump_info(info, profile)
        packed = raw_selected(label + '-versions', database, 'versions')['versions']
        raw_versions = parse_versions(inflate_complete(packed, 64 * 1024))
        bind_cdi(ids, versions, expected_ids(source), raw_versions)
        proof = verify_sources(actual, source, edited)
        require(proof['text_bytes'] > LEGACY_BYTES, 'authored source did not cross legacy limit')
        proof['metadata_ids_sha256'] = OWN.identity_digest(ids)
        proof['metadata_versions_sha256'] = OWN.identity_digest(versions)
        proof['dump_info_sha256'] = digest(info)
        proof['raw_versions_sha256'] = digest(packed)
        proof['metadata_versions'] = versions
        require(image(database) == unchanged, 'readback modified target image')
        case['proofs'][label] = proof
        save()
        return ids, versions

    def raw_selected(label, database, filename):
        unchanged = image(database)
        output = work / label
        expect_new(output)
        # Public read-only raw row query: --file-infobase explicitly selects
        # the File reader, despite the legacy command's mssql-dump-config name.
        # This reader always folds a completed stage, even without the main
        # flag: it is not a way to read active-only Config during staging.
        call(label, ['mssql-dump-config', '--file-infobase', database, '--file-name', filename,
                     '--platform', profile, '-o', output])
        remember_dir(output)
        output_identity = dirs[output]
        data_path = output / 'manifest.json'
        manifest_identity = bind_direct(data_path, output_identity)
        report = data_path.read_bytes()
        ledger = {'requested': filename, 'manifest_sha256': digest(report)}
        case.setdefault('raw_reports', {})[label] = ledger
        save()
        data = json.loads(report)
        tables = data.get('tables') if isinstance(data, dict) else None
        if isinstance(tables, list):
            # Preserve exact compact header evidence even if validation fails;
            # no raw payload or unbounded third-party report enters the receipt.
            ledger['table_count'] = len(tables)
            ledger['tables'] = []
            for table in tables[:2]:
                if isinstance(table, dict) and isinstance(table.get('rows'), list):
                    ledger['tables'].append({'table': table.get('table'), 'row_count': len(table['rows']),
                                             'rows': [{key: row.get(key) for key in ('file_name', 'part_no', 'data_size', 'binary_bytes', 'binary_path')}
                                                      for row in table['rows'][:4] if isinstance(row, dict)]})
            save()
        table_identity, actual_files = bind_raw_artifacts(output, output_identity, filename, manifest_identity)

        def read(relative):
            path = output / relative
            require(relative in actual_files, 'advertised raw file is not in actual artifact census')
            bind_direct(path, table_identity, saved=actual_files[relative])
            payload = path.read_bytes()
            bind_direct(path, table_identity, saved=actual_files[relative])
            return payload

        payloads = verify_raw_manifest(data, filename, read)
        require(bind_raw_artifacts(output, output_identity, filename, manifest_identity) == (table_identity, actual_files),
                'raw artifact identity drift during read')
        require(data_path.read_bytes() == report, 'raw manifest changed during read')
        require(image(database) == unchanged, 'raw read modified target image')
        ledger['payload_sha256'] = {name: digest(packed) for name, packed in payloads.items()}
        save()
        return payloads

    def active_archive(label, database):
        # config save --db binds the active-only File snapshot. The save
        # writer retains the stored packed payloads verbatim, and cf extract
        # returns the exact packed and unpacked bytes of the selected entry.
        unchanged = image(database)
        archive = work / (label + '.cf')
        expect_new(archive)
        config(label + '-save-db', database, ['config', 'save'], '--db', archive)
        remember_file(archive)
        archive_sha = SQL.fixture.sha(archive)
        output = work / label
        expect_new(output)
        call(label + '-extract', ['cf', 'extract', archive, 'versions', output])
        remember_dir(output)
        files = read_tree(output, dirs[output])
        require(set(files) == {'packed.bin', 'unpacked.bin'}, 'unexpected version extraction artifacts')
        require(inflate_complete(files['packed.bin'], 64 * 1024) == files['unpacked.bin'], 'extracted packed and plain versions disagree')
        check_file(archive)
        require(SQL.fixture.sha(archive) == archive_sha and image(database) == unchanged, 'active version read changed source')
        parse_versions(files['unpacked.bin'])
        proof = {'archive_sha256': archive_sha, 'raw_versions_sha256': digest(files['packed.bin'])}
        case['proofs'][label] = proof
        save()
        return proof

    def check_raw(label, database, edited):
        filename = IDENTITY + '.0'
        payloads = raw_selected(label, database, filename)
        result = verify_raw(payloads[filename], edited)
        # This selected closure also contains the exact owner descriptor.
        # Its independent source XML/version has already been checked; require
        # the complete physical stream too and retain both exact hashes.
        result['descriptor'] = verify_owner_descriptor(payloads[IDENTITY])
        case['proofs'][label] = result
        save()
        return result

    try:
        require(OWN.path_identity(root) == root_identity, 'owned run identity changed')
        require_absent(work)
        work.mkdir()
        created = True
        identity = bind_direct(work, root_identity, directory=True)
        for folder in (tmp, work / 'data'):
            expect_new(folder)
            folder.mkdir()
            remember_dir(folder)
        db = work / 'db'
        expect_new(db)
        db.mkdir()
        remember_dir(db)
        source, edit = work / 'source', work / 'edit'
        expect_new(source)
        write_tree(source, old)
        remember_dir(source)
        expect_new(edit)
        write_tree(edit, changed)
        remember_dir(edit)
        config('create', db, ['create'], '--create-database', '--locale=en_US', mutation=True)
        import_source('initial-import', db, source, old)
        config('initial-apply', db, ['config', 'apply'], '--dynamic=disable', '--force', mutation=True)
        baseline_cdi = check_export('baseline-export', db, old, False)
        baseline_raw = check_raw('baseline-raw', db, False)
        baseline_active = active_archive('baseline-active', db)
        require(baseline_active['raw_versions_sha256'] == case['proofs']['baseline-export']['raw_versions_sha256'],
                'baseline stored versions differ from effective export')
        file = db / '1Cv8.1CD'
        import_source('edit-import', db, edit, changed)
        staged_image = image(db)
        staged = staged_image[1]
        staged_cdi = check_export('staged-export', db, changed, True)
        verify_version_delta(baseline_cdi[1], staged_cdi[1])
        # config export is the effective view; --db is a config save option.
        # The deterministic complete active CF and its independently parsed
        # versions are exact without decoding a large body through a bounded
        # diagnostic extraction command.
        require(active_archive('staged-active', db) == baseline_active, 'active configuration changed during staging')
        require(image(db) == staged_image, 'stage export modified database')
        config('edit-apply', db, ['config', 'apply'], '--dynamic=disable', '--force', mutation=True)
        backup = db / '1Cv8.1CD.ibcmd-rs.bak'
        backup_identity = check_file(backup)
        require(SQL.fixture.sha(backup) == staged, 'recovery backup differs from exact staged preimage')
        settled_image = image(db)
        applied_cdi = check_export('applied-export', db, changed, True)
        require(applied_cdi == staged_cdi, 'published stored metadata versions differ from stage')
        applied_raw = check_raw('applied-raw', db, True)
        applied_active = active_archive('applied-active', db)
        require(applied_active['archive_sha256'] != baseline_active['archive_sha256'] and
                applied_active['raw_versions_sha256'] == case['proofs']['applied-export']['raw_versions_sha256'] and
                applied_active['raw_versions_sha256'] == case['proofs']['staged-export']['raw_versions_sha256'],
                'apply did not publish the exact staged version generation to active CONFIG')
        require(baseline_raw['plain_sha256'] != applied_raw['plain_sha256'] and baseline_raw['language_tuple_sha256'] == applied_raw['language_tuple_sha256'],
                'retained raw body did not change as intended')
        require(baseline_raw['descriptor'] == applied_raw['descriptor'], 'unrelated raw owner descriptor changed')
        settled = settled_image[1]
        config('repeat', db, ['config', 'apply'], '--dynamic=disable', '--force')
        require(image(db) == settled_image, 'no-stage repeat changed database')
        bind_direct(backup, dirs[db], saved=backup_identity)
        require(SQL.fixture.sha(backup) == staged, 'repeat changed recovery backup')
        restored = work / 'restored'
        expect_new(restored)
        restored.mkdir()
        remember_dir(restored)
        expect_new(restored / file.name)
        check_file(backup)
        check_custody()
        shutil.copyfile(backup, restored / file.name)
        remember_file(restored / file.name)
        check_file(backup)
        require(image(restored)[1] == staged, 'recovery source differs from staged preimage')
        config('restored-reapply', restored, ['config', 'apply'], '--dynamic=disable', '--force', mutation=True)
        require(check_export('recovered-export', restored, changed, True) == applied_cdi, 'recovered metadata identity/versions changed')
        require(case['proofs']['recovered-export']['dump_info_sha256'] == case['proofs']['applied-export']['dump_info_sha256'] and
                case['proofs']['recovered-export']['raw_versions_sha256'] == case['proofs']['applied-export']['raw_versions_sha256'],
                'recovered CDI or raw versions differs')
        require(check_raw('recovered-raw', restored, True) == applied_raw, 'recovery changed physical body')
        require(active_archive('recovered-active', restored) == applied_active,
                'recovery changed the complete active CF or its versions')
        require(image(db) == settled_image, 'recovery changed original settled database')
        bind_direct(backup, dirs[db], saved=backup_identity)
        require(SQL.fixture.sha(backup) == staged, 'recovery changed original staged backup')
        case.update(success=True, staged_sha256=staged, settled_sha256=settled)
    except Exception as error:
        case['error'] = str(error)
    finally:
        case['cleanup'] = {'complete': False}
        save()
        try:
            free_before = shutil.disk_usage(LAB).free
            removed = 0
            if created:
                require(identity is not None, 'partial case identity could not be bound; retain untouched')
                check_custody()
                actual_identity, inventory = OWN.scratch_inventory(work, root_identity)
                require(actual_identity == identity, 'File case identity changed before cleanup')
                case['cleanup']['inventory'] = inventory
                save()
                subprocess.run([str(SQL.PS), '-NoProfile', '-NonInteractive', '-Command', OWN.scratch_process_guard_script([identity[0]])],
                               check=True, capture_output=True, timeout=60, creationflags=subprocess.CREATE_NO_WINDOW)
                check_custody()
                OWN.remove_verified_scratch(work, root_identity, identity)
                removed = inventory['bytes']
            require_absent(work)
            case['cleanup'].update(complete=True, removed_bytes=removed, free_before=free_before,
                                   free_after=shutil.disk_usage(LAB).free)
        except Exception as error:
            case['cleanup']['error'] = str(error)
        save()
    return case['success'] and case['cleanup']['complete']


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--fixtures', type=Path, default=REPO / 'tests/fixtures/1c-fixtures')
    parser.add_argument('--profile', choices=PROFILES, action='append')
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    require(__debug__ and os.name == 'nt' and OWN.path_identity(LAB)[0].drive.upper() == 'F:', 'owned F lab required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name == 'ibcmd-rs.exe' and SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'sealed candidate differs')
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], env=own_env(), timeout=30))
    require(build.get('package') == 'ibcmd-rs' and build.get('commit') == args.commit and build.get('dirty') is False, 'sealed build identity differs')
    args.fixtures = args.fixtures.resolve(strict=True)
    pin = subprocess.check_output(['git', '-C', str(REPO), 'ls-tree', 'HEAD', 'tests/fixtures/1c-fixtures'], text=True, timeout=30).split()
    require(len(pin) == 4 and pin[:2] == ['160000', 'commit'] and subprocess.check_output(
        ['git', '-C', str(args.fixtures), 'rev-parse', 'HEAD'], text=True, timeout=30).strip() == pin[2], 'fixture checkout differs')
    require(not subprocess.check_output(['git', '-C', str(args.fixtures), 'status', '--porcelain', '--untracked-files=no'], timeout=30), 'fixture checkout modified')
    profiles = args.profile or list(PROFILES)
    require(len(set(profiles)) == len(profiles), 'duplicate profile')
    eligible = shutil.disk_usage(LAB).free >= SQL.RESERVE + PEAK
    print(json.dumps({'profiles': profiles, 'fixture_commit': pin[2], 'native_invocations': 0, 'eligible': eligible,
                      'rows': ROWS, 'cell_size': CELL_SIZE, 'peak_allowance_bytes': PEAK}), flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible, 'confirmed owned targets and lab reserve required')
    root = LAB / ('own-spreadsheet-source-file-' + uuid.uuid4().hex)
    root.mkdir()
    identity = OWN.path_identity(root)
    require(identity[0].parent == OWN.path_identity(LAB)[0], 'run escaped lab')
    manifest = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'fixture_commit': pin[2],
                'runner_sha256': SQL.fixture.sha(Path(__file__)), 'comparison_mode': 'own_roundtrip', 'native_invocations': 0,
                'cases': [], 'complete': False}
    SQL.save(root / 'manifest.json', manifest)
    for profile in profiles:
        old = authored_source(args.fixtures, profile, False)
        changed = authored_source(args.fixtures, profile, True)
        require({name for name in old if old[name] != changed[name]} == {BODY}, 'authored edit changed unrelated source')
        if not run_case(args, root, identity, profile, manifest, old, changed):
            print('case refused or cleanup incomplete', root / 'manifest.json', flush=True)
            return 1
    manifest['complete'] = True
    SQL.save(root / 'manifest.json', manifest)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
