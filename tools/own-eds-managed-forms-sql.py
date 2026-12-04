"""Own-only initial and retained publication of compact Table/Cube EDS managed forms.

Use the same public generated source donors as the EDS CF/File regression.
No external source connection or native configuration executable is used.
Each SQL database, source tree and CF is disposable; exact receipts survive.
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

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location('managed_forms_custody', Path(__file__).with_name('own-generated-managed-form-sql.py'))
HELPER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HELPER)
OWN, SQL, LAB = HELPER.OWN, HELPER.SQL, HELPER.LAB
REPO, PROFILES = HELPER.REPO, HELPER.PROFILES
require, write_tree, source_tree = HELPER.require, HELPER.write_tree, HELPER.source_tree
ROOT = 'CovNestedEDS_Full'
PROBES = (
    ('Table', 'Tables/CovTable', 'ProbeTableForm', 'e16a0000-0000-4000-8000-000000000011', '17816ebc-4068-496e-adc4-8879945a832f'),
    ('Cube', 'Cubes/CovCube', 'ProbeCubeForm', 'e16a0000-0000-4000-8000-000000000012', '3448e506-5add-4fce-a604-7305466b2d8e'),
)


def descriptor_uuid(data):
    root = ET.fromstring(data)
    return str(uuid.UUID(next(iter(root)).attrib['uuid']))


def source(profile):
    dialect = '2.20' if profile == PROFILES[0] else '2.21'
    empty = REPO / 'tests/fixtures/file-infobase' / ('empty-xml-8.3.27' if dialect == '2.20' else 'empty-xml-8.5.1')
    public = REPO / 'tests/fixtures/1c-fixtures/coverage' / profile / 'combined/native'
    tree = {'Configuration.xml': (empty/'Configuration.xml').read_bytes()}
    for language in sorted((empty/'Languages').glob('*.xml')):
        tree['Languages/' + language.name] = language.read_bytes()
    tree['Configuration.xml'] = HELPER.replace(
        tree['Configuration.xml'], '</ChildObjects>',
        f'<ExternalDataSource>{ROOT}</ExternalDataSource></ChildObjects>', 'root EDS declaration')
    root = f'ExternalDataSources/{ROOT}'
    for path in (root+'.xml', root+'/Cubes/CovCube/DimensionTables/CovDimensionTable.xml'):
        tree[path] = (public/path).read_bytes()
    donor = (public/(HELPER.DONOR+'.xml')).read_bytes()
    donor_id = descriptor_uuid(donor)
    body = (public/HELPER.BUTTON).read_bytes()
    owners = {}
    for kind, relative, form_name, identity, collection in PROBES:
        path = f'{root}/{relative}.xml'
        original = (public/path).read_bytes()
        owner = descriptor_uuid(original)
        tree[path] = HELPER.replace(original, '</ChildObjects>', f'<Form>{form_name}</Form></ChildObjects>', 'nested owner declaration')
        form = f'{root}/{relative}/Forms/{form_name}'
        tree[form+'.xml'] = HELPER.replace(
            HELPER.replace(donor, donor_id, identity, 'generated Form UUID'),
            HELPER.FORM_NAME, form_name, 'generated Form name')
        tree[form+'/Ext/Form.xml'] = body
        owners[identity] = {'owner': owner, 'class': collection, 'name': form_name,
                            'reference': f'ExternalDataSource.{ROOT}.{kind}.{relative.split("/")[-1]}.Form.{form_name}'}
    return dialect, tree, owners


def registry_forms(snapshot, expected, watched=None):
    root = HELPER.brace_tree(SQL.registry_plain(snapshot))
    def atom(value):
        require(isinstance(value, tuple) and len(value) == 2 and value[0] == 'atom', 'invalid Registry atom')
        return value[1]
    require(isinstance(root, list) and len(root) == 3 and atom(root[0]) == '4', 'invalid Registry envelope')
    classes, records = root[1], root[2]
    require(int(atom(classes[0])) == len(classes)-1 and int(atom(records[0]))*7 == len(records)-1, 'Registry census differs')
    class_ids = [atom(item) for item in classes[1:]]
    found = {}
    for start in range(1, len(records), 7):
        identity = atom(records[start])
        if identity not in (expected if watched is None else watched):
            continue
        require(identity not in found, 'duplicate EDS Form Registry identity')
        found[identity] = {'owner': atom(records[start+1]),
                           'class': class_ids[int(atom(records[start+2]))],
                           'name': records[start+3]}
    require(found == {identity: {key: row[key] for key in ('owner','class','name')} for identity,row in expected.items()}, 'EDS Form Registry owner/class/name differs')
    return found


def retained_states(exact):
    edited = dict(exact)
    descriptor_edit = dict(exact)
    bodyless = dict(exact)
    absent = dict(exact)
    for _, relative, form_name, _, _ in PROBES:
        parent = f'ExternalDataSources/{ROOT}/{relative}.xml'
        form = f'ExternalDataSources/{ROOT}/{relative}/Forms/{form_name}'
        descriptor, body = form+'.xml', form+'/Ext/Form.xml'
        edited[body] = HELPER.replace(exact[body], '\t\t\t<Check>true</Check>\r\n', '', body)
        descriptor_edit[body] = edited[body]
        descriptor_edit[descriptor] = HELPER.replace(exact[descriptor], '<IncludeHelpInContents>false', '<IncludeHelpInContents>true', descriptor)
        del bodyless[body]
        for path in list(absent):
            if path == descriptor or path.startswith(form+'/'):
                del absent[path]
        declaration = f'<Form>{form_name}</Form>'.encode('utf8')
        require(exact[parent].count(declaration) == 1, 'canonical Form declaration differs')
        absent[parent] = b''.join(line for line in exact[parent].splitlines(keepends=True) if line.strip() != declaration)
    return (('edit-body', edited, True, True),
            ('edit-descriptor', descriptor_edit, True, True),
            ('restore', exact, True, True),
            ('bodyless', bodyless, True, False),
            ('restore-body', exact, True, True),
            ('remove', absent, False, False),
            ('readd', exact, True, True))


class Case(OWN.OwnCase):
    def run_case(self):
        dialect, authored, owners = source(self.profile)
        author = self.run/'seed-author'
        write_tree(author, authored)
        self.receipt['generated_source_hashes'] = HELPER.hashes(authored)
        seed = self.run/'seed-file'
        seed.mkdir()
        cf = seed/'generated.cf'
        expected = self.run/'canonical-seed'
        binary = self.args.binary
        self.call('own-cf-bootstrap', [binary, 'cf', 'bootstrap', '--base-free', '--platform', self.profile, author, cf], own=True)
        self.call('own-cf-export', [binary, 'cf', 'export', '--source-version', dialect, cf, expected], own=True)
        exact = source_tree(expected)
        self.receipt['canonical_source_hashes'] = HELPER.hashes(exact)
        self.receipt['cf_sha256'] = HELPER.sha(cf)
        db = self.own_db
        self.create(db)
        self.config('own-create', db, 'create', '--create-database', '--locale=en_US')
        ingress = self.case.rsplit('-', 1)[-1]
        require(ingress in ('xml','cf'), 'unrepresented initial EDS ingress')
        self.receipt['ingress'] = ingress
        if ingress == 'cf':
            self.config('own-load', db, 'config', 'load', cf)
        else:
            self.import_source('own-import', author)
        self.apply('own-apply', self.capture('initial-staged'))
        applied = self.capture('initial-applied')
        require(SQL.stage_empty(applied), 'initial publication left a stage')
        require(not any(name.lower().startswith('edbt') or name.lower().startswith('_edbt') for name in applied['tables']), 'external virtual table became a physical table')
        active = HELPER.config_names(applied)
        require(all(identity in active and identity+'.0' in active for identity in owners), 'missing active Form descriptor/body')
        self.receipt['registry_forms'] = registry_forms(applied, owners)
        help_cache = HELPER.help_entries(applied)
        require(not any(identity in help_cache for identity in owners), 'unreferenced EDS Form acquired a default role')
        actual = self.run/'applied-export'
        self.export('own-export', actual)
        result = source_tree(actual)
        differences = sorted(key for key in exact.keys() | result.keys() if exact.get(key) != result.get(key))
        self.receipt['source_differences'] = differences
        require(not differences, 'initial SQL source differs from own CF: '+str(differences))
        cdi = ET.parse(actual/'ConfigDumpInfo.xml').getroot()
        names = {attr for node in cdi.iter() for key,attr in node.attrib.items() if key.lower() == 'name'}
        require(all(row['reference'] in names for row in owners.values()), 'ConfigDumpInfo lost nested Form canonical name')
        self.apply('own-repeat', applied)
        repeated = self.capture('repeated')
        delta = SQL.differences(applied, repeated)
        require(delta['catalog_equal'] and not delta['tables_changed'], 'repeat changed the published database')
        initial_caches = {name: hashlib.sha256(SQL.param_plain(applied, name)).hexdigest() for name in HELPER.CACHE_NAMES}
        baseline_names = SQL.dbnames_payloads(applied)
        before = repeated
        self.receipt['retained'] = []
        self.record()
        for label, expected_source, member, body in retained_states(exact):
            target = self.run/(label+'-source')
            write_tree(target, expected_source)
            self.import_source(label+'-import', target)
            staged = self.capture(label+'-staged')
            self.stage_change(label+'-stage-delta', before, staged)
            self.apply(label+'-apply', staged)
            current = self.capture(label+'-applied')
            publication = SQL.differences(before, current)
            require(publication['catalog_equal'] and not publication['nonservice_tables_changed'], label+': changed physical schema or nonservice rows')
            require(SQL.stage_empty(current) and SQL.dbnames_payloads(current) == baseline_names, label+': stage/DBNames differs')
            active = HELPER.config_names(current)
            require(all((identity in active) == member and (identity+'.0' in active) == body for identity in owners), label+': Form row census differs')
            actual_forms = registry_forms(current, owners if member else {}, owners)
            require(not any(identity in HELPER.help_entries(current) for identity in owners), label+': unreferenced EDS Form acquired a default role')
            output = self.run/(label+'-export')
            self.export(label+'-export', output)
            emitted = source_tree(output)
            diffs = sorted(key for key in expected_source.keys() | emitted.keys() if expected_source.get(key) != emitted.get(key))
            caches = {name: hashlib.sha256(SQL.param_plain(current, name)).hexdigest() for name in HELPER.CACHE_NAMES}
            self.apply(label+'-repeat', current)
            after_repeat = self.capture(label+'-repeated')
            repeated_delta = SQL.differences(current, after_repeat)
            inverse = expected_source != exact or caches == initial_caches
            state = {'label':label,'source_differences':diffs,'registry_forms':actual_forms,
                     'caches':caches,'inverse_caches_exact':inverse,'publication':publication,'repeat':repeated_delta}
            self.receipt['retained'].append(state)
            self.record()
            require(not diffs and inverse and repeated_delta['catalog_equal'] and not repeated_delta['tables_changed'], label+': source/inverse/repeat differs')
            before = after_repeat
        self.receipt.update(success=True, initial_source_exact=True, stage_empty=True, repeat_exact=True, config_dump_info_nested_names=True)
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend', choices=('mssql','postgres','all'), default='all')
    parser.add_argument('--ingress', choices=('xml','cf','all'), default='all')
    parser.add_argument('--profile', action='append', choices=PROFILES)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    require(__debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'owned laboratory required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name == 'ibcmd-rs.exe' and HELPER.sha(args.binary) == args.binary_sha256.lower(), 'sealed binary hash differs')
    env = {key:value for key,value in os.environ.items() if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary),'build-info'], env=env, timeout=30))
    require(build.get('package') == 'ibcmd-rs' and build.get('commit') == args.commit and build.get('dirty') is False, 'sealed build identity differs')
    pin = subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pin) == 4 and pin[:2] == ['160000','commit'], 'fixture pin unavailable')
    require(subprocess.check_output(['git','-C',str(REPO/'tests/fixtures/1c-fixtures'),'rev-parse','HEAD'],text=True,timeout=30).strip() == pin[2], 'fixture checkout differs')
    args.native27 = args.native85 = args.binary
    profiles = args.profile or PROFILES
    backends = ('mssql','postgres') if args.backend == 'all' else (args.backend,)
    ingress = ('xml','cf') if args.ingress == 'all' else (args.ingress,)
    require(len(set(profiles)) == len(profiles), 'duplicate profile')
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file() and SQL.PS.is_file(), 'MSSQL custody tools unavailable')
        args.sqlcmd = args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items():
            require(HELPER.sha(LAB/name) == digest, 'MSSQL custody helper differs')
    else:
        args.sqlcmd = None
    if 'postgres' in backends:
        require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PostgreSQL unavailable')
    plans = {profile: HELPER.hashes(source(profile)[1]) for profile in profiles}
    free = shutil.disk_usage(LAB).free
    eligible = free >= SQL.RESERVE + 3*SQL.GIB
    print(json.dumps({'native_invocations':0,'profiles':profiles,'backend':backends,'fixture_commit':pin[2],
                      'ingress':ingress,'cases':len(profiles)*len(backends)*len(ingress),
                      'source_files':{profile:len(files) for profile,files in plans.items()},
                      'free_bytes':free,'eligible':eligible}, indent=2), flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible, 'owned target confirmation and disk reserve required')
    root = LAB/('own-eds-managed-forms-sql-'+uuid.uuid4().hex)
    root.mkdir()
    print(root, flush=True)
    manifest = {'build_info':build,'binary_sha256':args.binary_sha256.lower(),'fixture_commit':pin[2],
                'runner_sha256':HELPER.sha(Path(__file__)),'native_invocations':0,'complete':False,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        for backend in backends:
            for route in ingress:
                case = Case(args,root,backend,(profile,'eds-managed-lifecycle-'+route,REPO,REPO,{'source':plans[profile]},{'source':plans[profile]},None))
                try:
                    case.run_case()
                except Exception as error:
                    case.receipt.update(success=False,error=str(error)); case.record()
                finally:
                    case.cleanup()
                manifest['cases'].append({'profile':profile,'backend':backend,'ingress':route,'success':case.receipt.get('success',False),
                                          'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],
                                          'receipt_sha256':HELPER.sha(case.run/'manifest.json')})
                SQL.save(root/'manifest.json',manifest)
    manifest['complete'] = True
    SQL.save(root/'manifest.json',manifest)
    print('manifest', root/'manifest.json', HELPER.sha(root/'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
