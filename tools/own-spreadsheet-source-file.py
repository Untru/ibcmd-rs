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
LANGUAGE_WIRE = b'{"ru","ru",0,1,"ru","Russian","Russian",0}'
MOXCEL_PREFIX = b'MOXCEL\0\x08\0\x01\0\x0c\0\xef\xbb\xbf{8,1,12,\r\n' + LANGUAGE_WIRE + b',\r\n'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def document(edited, rows=ROWS, cell_size=CELL_SIZE):
    # The same shape as authored_spreadsheet_patch_crosses_legacy_eight_mib_limit,
    # with the exporter-owned vgRows:0 made explicit in both source versions.
    lines = ['\ufeff<?xml version="1.0" encoding="UTF-8"?>',
             '<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">',
             '\t<languageSettings>', '\t\t<currentLanguage>ru</currentLanguage>',
             '\t\t<defaultLanguage>ru</defaultLanguage>', '\t\t<languageInfo>',
             '\t\t\t<id>ru</id>', '\t\t\t<code>Russian</code>',
             '\t\t\t<description>Russian</description>', '\t\t</languageInfo>',
             '\t</languageSettings>', '\t<columns>', '\t\t<size>1</size>', '\t</columns>']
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
        require(b'<!' not in data and data.count(b'<?') == 1, 'unsupported XML markup')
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


def verify_document(data, edited, rows=ROWS, cell_size=CELL_SIZE):
    # Symmetric structural equality, exact leaf text, namespaces, attributes,
    # child order and count. The independent writer grammar admits no extra
    # fields or omitted rows. Representation is not learned from roundtrip.
    expected = document(edited, rows, cell_size)
    actual = xml_tree(data)
    same_node(actual, xml_tree(expected))
    items = actual.findall(MXL + 'rowsItem')
    sizes = [len(item.find(f'{MXL}row/{MXL}c/{MXL}c/{MXL}tl/{CORE}item/{CORE}content').text.encode('utf8'))
             for item in items]
    return {'rows': len(items), 'text_bytes': sum(sizes), 'xml_bytes': len(data),
            'xml_sha256': digest(data), 'canonical_sha256': digest(expected),
            'exact_canonical_bytes': data == expected}


def verify_sources(actual, expected, edited, rows=ROWS, cell_size=CELL_SIZE):
    require(set(actual) == set(expected), 'source file inventory differs')
    for name, data in expected.items():
        if name != BODY:
            require(actual[name] == data, f'unrelated source differs: {name}')
    result = verify_document(actual[BODY], edited, rows, cell_size)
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
            DESCRIPTOR: descriptor, BODY: document(edited)}


def expected_ids(source):
    root = ET.fromstring(source['Configuration.xml']).find(MD + 'Configuration')
    language = ET.fromstring(source['Languages/Русский.xml']).find(MD + 'Language')
    return {'Configuration.' + root.findtext(f'{MD}Properties/{MD}Name'): root.get('uuid'),
            'Language.Русский': language.get('uuid'), f'CommonTemplate.{NAME}': IDENTITY,
            f'CommonTemplate.{NAME}.Template': IDENTITY + '.0'}


def write_tree(folder, tree):
    folder.mkdir()
    for name, data in tree.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def read_tree(folder):
    tree = {}
    pending = [folder]
    while pending:
        path = pending.pop()
        resolved = OWN.path_identity(path)[0]
        require(resolved == folder.resolve() or resolved.is_relative_to(folder.resolve()), 'source escaped owned export')
        if path.is_dir():
            pending.extend(path.iterdir())
        else:
            tree[path.relative_to(folder).as_posix()] = path.read_bytes()
    return tree


def own_env():
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    return env


def run_case(args, root, root_identity, profile, manifest, old, changed):
    require(shutil.disk_usage(LAB).free >= SQL.RESERVE + PEAK, 'insufficient per-case reserve')
    work = root / ('file-' + profile)
    work.mkdir()
    identity = OWN.path_identity(work)
    case = {'profile': profile, 'success': False, 'steps': [], 'proofs': {}, 'native_invocations': 0}
    manifest['cases'].append(case)
    save = lambda: SQL.save(root / 'manifest.json', manifest)
    save()
    env = own_env()
    tmp = work / 'tmp'
    env.update(TEMP=str(tmp), TMP=str(tmp))

    def call(label, command):
        require(OWN.path_identity(work) == identity and OWN.path_identity(root) == root_identity, 'owned case identity changed')
        require(shutil.disk_usage(LAB).free >= SQL.RESERVE, 'lab reserve exhausted')
        require(SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'sealed binary changed')
        proc = subprocess.run([str(args.binary), *map(str, command)], cwd=work, env=env, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=300, creationflags=subprocess.CREATE_NO_WINDOW)
        case['steps'].append({'label': label, 'exit': proc.returncode,
                              'stdout_sha256': digest(proc.stdout), 'stderr_sha256': digest(proc.stderr)})
        if proc.returncode:
            case['failure_stderr'] = proc.stderr.decode('utf8', 'replace')[:4000]
        save()
        print(profile, label, proc.returncode, flush=True)
        require(proc.returncode == 0, label + ' refused')

    def target(database):
        require(database.name in ('db', 'restored') and OWN.path_identity(database)[0].parent == identity[0], 'unowned File target')
        file = database / '1Cv8.1CD'
        if file.exists():
            require(OWN.path_identity(file)[0].parent == database.resolve(strict=True), 'unowned File image')

    def config(label, database, command, *arguments):
        target(database)
        call(label, ['infobase', *command, '--db-path=' + str(database), '--platform=' + profile,
                     '--data=' + str(work / 'data'), *arguments])

    def check_export(label, database, source, edited, active=False):
        output = work / label
        require(not output.exists(), 'export target already exists')
        config(label, database, ['config', 'export'], *(['--db'] if active else []), output)
        actual = read_tree(output)
        require('ConfigDumpInfo.xml' in actual, 'ConfigDumpInfo missing')
        info = actual.pop('ConfigDumpInfo.xml')
        ids, versions = OWN.dump_info(info, profile)
        require({name: val[0] for name, val in ids.items()} == expected_ids(source), 'independent metadata identity census differs')
        proof = verify_sources(actual, source, edited)
        require(proof['text_bytes'] > LEGACY_BYTES, 'authored source did not cross legacy limit')
        proof['metadata_ids_sha256'] = OWN.identity_digest(ids)
        proof['metadata_versions_sha256'] = OWN.identity_digest(versions)
        proof['dump_info_sha256'] = digest(info)
        case['proofs'][label] = proof
        save()
        return ids

    def check_raw(label, database, edited):
        target(database)
        output = work / label
        require(not output.exists(), 'raw target already exists')
        filename = IDENTITY + '.0'
        # Public read-only raw row query: --file-infobase explicitly selects
        # the File reader, despite the legacy command's mssql-dump-config name.
        call(label, ['mssql-dump-config', '--file-infobase', database, '--file-name', filename,
                     '--platform', profile, '-o', output])
        output_identity = OWN.path_identity(output)
        require(output_identity[0].parent == identity[0], 'raw output escaped owned case')
        data_path = output / 'manifest.json'
        require(OWN.path_identity(data_path)[0].parent == output_identity[0], 'raw manifest escaped output')
        data = json.loads(data_path.read_bytes())
        require(data['subprocess_journal'] == [], 'unexpected subprocess in File row read')
        tables = [table for table in data['tables'] if table['rows']]
        require(len(tables) == 1 and tables[0]['table'].lower() == 'config', 'unexpected raw table census')
        packed = bytearray()
        for part, row in enumerate(tables[0]['rows']):
            relative = f'{tables[0]["table"]}/{filename}__part{part}.bin'
            require(row['file_name'] == filename and row['part_no'] == part and row['binary_path'] == relative, 'raw row identity differs')
            path = output / relative
            require(OWN.path_identity(path.parent)[0].parent == output_identity[0] and
                    OWN.path_identity(path)[0].parent == path.parent.resolve(strict=True), 'raw row escaped output')
            payload = path.read_bytes()
            require(len(payload) == row['data_size'] == row['binary_bytes'], 'raw row length differs')
            packed.extend(payload)
        result = verify_raw(bytes(packed), edited)
        case['proofs'][label] = result
        save()
        return result

    try:
        require(identity[0].parent == root_identity[0], 'case escaped owned run')
        tmp.mkdir()
        db = work / 'db'
        db.mkdir()
        source, edit = work / 'source', work / 'edit'
        write_tree(source, old)
        write_tree(edit, changed)
        config('create', db, ['create'], '--create-database', '--locale=en_US')
        config('initial-import', db, ['config', 'import'], source)
        config('initial-apply', db, ['config', 'apply'], '--dynamic=disable', '--force')
        ids = check_export('baseline-export', db, old, False)
        baseline_raw = check_raw('baseline-raw', db, False)
        file = db / '1Cv8.1CD'
        config('edit-import', db, ['config', 'import'], edit)
        staged = SQL.fixture.sha(file)
        require(check_export('staged-export', db, changed, True) == ids, 'staged metadata identity changed')
        require(check_export('staged-active-export', db, old, False, active=True) == ids, 'active changed during staging')
        require(case['proofs']['staged-active-export']['dump_info_sha256'] == case['proofs']['baseline-export']['dump_info_sha256'],
                'active metadata versions changed during staging')
        require(SQL.fixture.sha(file) == staged, 'stage export modified database')
        config('edit-apply', db, ['config', 'apply'], '--dynamic=disable', '--force')
        backup = db / '1Cv8.1CD.ibcmd-rs.bak'
        OWN.path_identity(backup)
        require(SQL.fixture.sha(backup) == staged, 'recovery backup differs from exact staged preimage')
        require(check_export('applied-export', db, changed, True) == ids, 'published metadata identity changed')
        applied_raw = check_raw('applied-raw', db, True)
        require(baseline_raw['plain_sha256'] != applied_raw['plain_sha256'] and baseline_raw['language_tuple_sha256'] == applied_raw['language_tuple_sha256'],
                'retained raw body did not change as intended')
        settled = SQL.fixture.sha(file)
        config('repeat', db, ['config', 'apply'], '--dynamic=disable', '--force')
        require(SQL.fixture.sha(file) == settled, 'no-stage repeat changed database')
        restored = work / 'restored'
        restored.mkdir()
        shutil.copyfile(backup, restored / file.name)
        require(SQL.fixture.sha(restored / file.name) == staged, 'recovery source differs from staged preimage')
        config('restored-reapply', restored, ['config', 'apply'], '--dynamic=disable', '--force')
        require(check_export('recovered-export', restored, changed, True) == ids, 'recovered metadata identity changed')
        require(check_raw('recovered-raw', restored, True) == applied_raw, 'recovery changed physical body')
        case.update(success=True, staged_sha256=staged, settled_sha256=settled)
    except Exception as error:
        case['error'] = str(error)
    finally:
        case['cleanup'] = {'complete': False}
        save()
        try:
            free_before = shutil.disk_usage(LAB).free
            actual_identity, inventory = OWN.scratch_inventory(work, root_identity)
            require(actual_identity == identity, 'File case identity changed before cleanup')
            case['cleanup']['inventory'] = inventory
            save()
            subprocess.run([str(SQL.PS), '-NoProfile', '-NonInteractive', '-Command', OWN.scratch_process_guard_script([identity[0]])],
                           check=True, capture_output=True, timeout=60, creationflags=subprocess.CREATE_NO_WINDOW)
            OWN.remove_verified_scratch(work, root_identity, identity)
            case['cleanup'].update(complete=True, removed_bytes=inventory['bytes'], free_before=free_before,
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
