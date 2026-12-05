"""Own-only initial and retained publication of compact Table/Cube EDS managed forms.

Use the same public generated source donors as the EDS CF/File regression.
No external source connection or native configuration executable is used.
Each SQL database, source tree and CF is disposable; exact receipts survive.
"""

import argparse
import base64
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

# Frozen, generated Coverage control; no application data or source connection.
APPEND_RECEIPT = '51beaa26903d91b4fe1b0d2ca4a3eb4edda9d8a74c6782fbf700579a7925034e'
INITIAL_RECEIPTS = {
    PROFILES[0]: 'b5ba193e86c696bbb6ae2f55e5aeb39ff6cce230503e0051c61d7d48ff47a2ab',
    PROFILES[1]: 'ed6e5b8f652aa78c5478ebed00a14174ee3e5bda5e5209c2f017a0af48c0f1f8',
}
APPEND_PATH = 'ExternalDataSources/CovNestedEDS_Full/Tables/CovTable.xml'
APPEND_REFERENCE = 'ExternalDataSource.CovNestedEDS_Full.Table.CovTable.Field.CovExtraField'
XDTO = 'ea13a2c9-0c2f-40fa-b855-710387e3271d.si'


def append_control(profile):
    replay = LAB/'existing-eds-append-source-91fd16f26-7d3e2398'
    original = LAB/'native-original-nested-eds-coverage-oracle-20261203'/profile
    oracle = LAB/'existing-nested-eds-update-fc6b93b1a-663290ae'/profile/'extra-field'
    require(HELPER.sha(replay/'manifest.json') == APPEND_RECEIPT, 'appended field replay receipt differs')
    require(HELPER.sha(original/'receipt.json') == INITIAL_RECEIPTS[profile], 'native initial control receipt differs')
    case, = [item for item in json.loads((replay/'manifest.json').read_text(encoding='utf8'))['cases'] if item['profile'] == profile]
    require(case['strict_pass'] and HELPER.sha(original/'applied.1CD') == case['frozen_sha256'], 'frozen initial File control differs')
    require(HELPER.sha(oracle/'manifest.json') == case['oracle_receipt_sha256'], 'native append receipt differs')
    native = json.loads((oracle/'manifest.json').read_text(encoding='utf8'))
    snapshot = oracle/'native-applied.json'
    require(HELPER.sha(snapshot) == native['snapshots']['native-applied']['raw_snapshot_sha256'], 'native applied snapshot differs')
    target = source_tree(replay/profile/'source')
    require(HELPER.hashes(target) == {k:v for k,v in case['source_census'].items() if k != 'ConfigDumpInfo.xml'}, 'frozen append XML differs')
    original_manifest = json.loads((original/'receipt.json').read_text(encoding='utf8'))
    baseline = {k:v for k,v in original_manifest['native_expected_tree'].items() if k != 'ConfigDumpInfo.xml'}
    require(set(baseline) == set(target) and [k for k,v in HELPER.hashes(target).items() if v != baseline[k]] == [APPEND_PATH], 'not the measured single-field append')
    name, = case['changed_owner_names']
    rows = [row for row in json.loads(snapshot.read_text(encoding='utf8'))['services']['FILES'] if row['name'].lower() == name]
    require(len(rows) == 1 and rows[0]['part'] == 0, 'native EDB owner is not unique')
    expected_edb = inflate(bytes.fromhex(rows[0]['hex']))
    return original/'applied.1CD', baseline, target, name, expected_edb


def native_initial_cache_control(profile):
    original = LAB/'native-original-nested-eds-coverage-oracle-20261203'/profile
    require(HELPER.sha(original/'receipt.json') == INITIAL_RECEIPTS[profile], 'native initial control receipt differs')
    receipt = json.loads((original/'receipt.json').read_text(encoding='utf8'))
    snapshot = original/'applied.json'
    require(HELPER.sha(snapshot) == receipt['applied_snapshot_sha256'], 'native initial snapshot differs')
    services = json.loads(snapshot.read_text(encoding='utf8'))['services']
    def bodies(rows, selected):
        result = {}
        for row in rows:
            name = row['name'].lower()
            if not selected(name):
                continue
            require(row['part'] == 0 and name not in result, 'native control has unexpected multipart body')
            result[name] = inflate(bytes.fromhex(row['hex']))
        return result
    return bodies(services['FILES'], lambda name:name.startswith('edb_')), bodies(services['PARAMS'], lambda name:name in (SQL.REGISTRY,XDTO))


def inflate(packed):
    decoder = zlib.decompressobj(-15)
    plain = decoder.decompress(packed) + decoder.flush()
    require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail, 'invalid complete compressed EDB stream')
    return plain


def edb_rows(snapshot):
    files, = [rows for name,rows in snapshot['tables'].items() if name.lower() == 'files']
    result = {}
    for row in files:
        fields = {k.lower():v for k,v in row.items()}
        name = fields['filename'].lower()
        if not name.startswith('edb_'):
            continue
        require(fields['partno'] == 0 and name not in result, 'unexpected EDB owner parts')
        value = fields['binarydata']
        packed = base64.b64decode(value['binary'], validate=True) if isinstance(value, dict) else bytes.fromhex(value[2:])
        result[name] = (fields['datasize'],fields['attributes'],packed)
    return result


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


class AppendFieldCase(OWN.OwnCase):
    """A real existing-source transition, not an initial-only planner test."""

    def run_case(self):
        frozen, baseline, target, owner, expected_edb = append_control(self.profile)
        frozen_hash = HELPER.sha(frozen)
        seed = self.run/'seed-file'
        seed.mkdir()
        copy = seed/'1Cv8.1CD'
        shutil.copyfile(frozen, copy)
        require(HELPER.sha(copy) == frozen_hash, 'disposable File seed differs')
        initial = self.run/'canonical-seed'
        self.call('own-export-file-seed', [self.args.binary, 'infobase', 'config', 'export', '--db-path='+str(seed), '--platform='+self.profile, '--data='+str(self.run/'seed-export-data'), initial], own=True)
        require(HELPER.sha(copy) == HELPER.sha(frozen) == frozen_hash and HELPER.hashes(source_tree(initial)) == baseline, 'frozen File seed or canonical source differs')
        self.receipt['frozen_file_sha256'] = frozen_hash
        self.receipt['target_source_hashes'] = HELPER.hashes(target)
        self.record()
        db = self.own_db
        self.create(db)
        self.config('own-create', db, 'create', '--create-database', '--locale=en_US')
        self.import_source('initial-import', initial)
        self.apply('initial-apply', self.capture('initial-staged'))
        before = self.capture('initial-applied')
        require(SQL.stage_empty(before), 'initial publication left a stage')
        initial_export = self.run/'initial-export'
        self.export('initial-export', initial_export)
        require(HELPER.hashes(source_tree(initial_export)) == baseline, 'initial SQL source differs from frozen File')
        before_ids, before_versions = OWN.dump_info((initial_export/'ConfigDumpInfo.xml').read_bytes(), self.profile)
        old_edbs = edb_rows(before)
        require(len(old_edbs) == 12 and owner in old_edbs, 'initial EDB owner census differs')
        self.receipt['before_identity_sha256'] = OWN.identity_digest(before_ids)
        self.record()
        changed = self.run/'append-source'
        write_tree(changed, target)
        self.import_source('append-import', changed)
        staged = self.capture('append-staged')
        self.stage_change('append-stage-delta', before, staged)
        self.apply('append-apply', staged)
        after = self.capture('append-applied')
        delta = SQL.differences(before, after)
        self.receipt['append_publication'] = delta
        require(delta['catalog_equal'] and not delta['nonservice_tables_changed'], 'append changed schema or nonservice rows')
        require(SQL.stage_empty(after) and SQL.dbnames_payloads(after) == SQL.dbnames_payloads(before), 'append stage or DBNames differs')
        edbs = edb_rows(after)
        require(edbs.keys() == old_edbs.keys(), 'append changed EDB owner census')
        changed_edbs = sorted(name for name in edbs if edbs[name] != old_edbs[name])
        expected_hash = hashlib.sha256(expected_edb).hexdigest()
        actual_hash = hashlib.sha256(inflate(edbs[owner][2])).hexdigest()
        self.receipt['edb_proof'] = {'changed':changed_edbs,'retained':len(edbs)-len(changed_edbs),
                                     'native_plain_sha256':expected_hash,'candidate_plain_sha256':actual_hash}
        cache_delta = {name: SQL.param_plain(before, name) != SQL.param_plain(after, name) for name in (SQL.REGISTRY,XDTO)}
        self.receipt['cache_delta'] = cache_delta
        self.record()
        require(changed_edbs == [owner] and actual_hash == expected_hash, 'append EDB change or native payload differs')
        require(all(cache_delta.values()), 'Registry/XDTO were not both refreshed')
        actual = self.run/'appended-export'
        self.export('append-export', actual)
        actual_tree = source_tree(actual)
        source_diff = sorted(k for k in target.keys() | actual_tree.keys() if target.get(k) != actual_tree.get(k))
        after_ids, after_versions = OWN.dump_info((actual/'ConfigDumpInfo.xml').read_bytes(), self.profile)
        expected_new_id = next(node.attrib['uuid'] for node in ET.fromstring(target[APPEND_PATH]).iter() if node.tag.endswith('}Field') and any(child.text == 'CovExtraField' for child in node.iter() if child.tag.endswith('}Name')))
        added = after_ids.keys() - before_ids.keys()
        retained_ids = all(after_ids.get(k) == v for k,v in before_ids.items())
        version_changes = sorted(k for k,v in before_versions.items() if after_versions.get(k) != v)
        self.receipt.update(source_differences=source_diff, retained_ids_exact=retained_ids,
                            added_identities=sorted(added), after_identity_sha256=OWN.identity_digest(after_ids),
                            generation_changes=version_changes)
        self.record()
        require(not source_diff and added == {APPEND_REFERENCE} and retained_ids and after_ids[APPEND_REFERENCE][0] == expected_new_id, 'append XML/ConfigDumpInfo identities differ')
        self.apply('append-repeat', after)
        repeated = self.capture('append-repeated')
        repeat = SQL.differences(after, repeated)
        require(repeat['catalog_equal'] and not repeat['tables_changed'], 'repeat changed published database')
        if self.args.scenario == 'field-inverse':
            self.inverse(initial, baseline, before, before_ids, old_edbs, owner, repeated)
        require(HELPER.sha(frozen) == frozen_hash and append_control(self.profile)[1:] == (baseline,target,owner,expected_edb), 'immutable append control changed')
        self.receipt.update(success=True, repeat_exact=True, stage_empty=True, repeat=repeat)
        self.record()

    def inverse(self, initial, baseline, before, before_ids, old_edbs, owner, appended):
        self.import_source('inverse-import', initial)
        staged = self.capture('inverse-staged')
        self.stage_change('inverse-stage-delta', appended, staged)
        self.apply('inverse-apply', staged)
        after = self.capture('inverse-applied')
        delta = SQL.differences(appended, after)
        require(delta['catalog_equal'] and not delta['nonservice_tables_changed'] and SQL.stage_empty(after), 'inverse changed schema/nonservice data or left stage')
        require(SQL.dbnames_payloads(before) == SQL.dbnames_payloads(after), 'inverse changed DBNames')
        restored = edb_rows(after)
        require(restored.keys() == old_edbs.keys(), 'inverse EDB census differs')
        exact = {name: inflate(row[2]) == inflate(restored[name][2]) for name,row in old_edbs.items()}
        require(all(exact.values()) and all(restored[name] == old_edbs[name] for name in restored if name != owner), 'inverse EDB payloads differ')
        caches = {name: SQL.param_plain(before, name) == SQL.param_plain(after, name) for name in (SQL.REGISTRY,XDTO)}
        require(all(caches.values()), 'inverse Registry/XDTO differs from initial state')
        native_edbs, native_caches = native_initial_cache_control(self.profile)
        require(native_edbs.keys() == restored.keys() and set(native_caches) == set(caches), 'native initial cache census differs')
        native_edb_exact = {name: inflate(restored[name][2]) == payload for name,payload in native_edbs.items()}
        native_cache_exact = {name: SQL.param_plain(after, name) == payload for name,payload in native_caches.items()}
        self.receipt['inverse_native_file_comparison'] = {'edb_logical_exact':native_edb_exact,'cache_logical_exact':native_cache_exact}
        self.record()
        require(all(native_edb_exact.values()) and all(native_cache_exact.values()), 'inverse differs from the independently frozen native initial payloads')
        output = self.run/'inverse-export'
        self.export('inverse-export', output)
        require(HELPER.hashes(source_tree(output)) == baseline, 'inverse source differs')
        ids, _ = OWN.dump_info((output/'ConfigDumpInfo.xml').read_bytes(), self.profile)
        require(ids == before_ids, 'inverse ConfigDumpInfo identities differ')
        self.apply('inverse-repeat', after)
        repeated = self.capture('inverse-repeated')
        repeat = SQL.differences(after, repeated)
        require(repeat['catalog_equal'] and not repeat['tables_changed'], 'inverse repeat changed published database')
        self.receipt['inverse'] = {'cache_exact':caches,'edb_logical_exact':exact,'identity_sha256':OWN.identity_digest(ids),'publication':delta,'repeat':repeat,'success':True}
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend', choices=('mssql','postgres','all'), default='all')
    parser.add_argument('--scenario', choices=('forms','append-field','field-inverse'), default='forms')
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
    if args.scenario in ('append-field','field-inverse'):
        require(args.ingress in ('all','xml'), 'appended-field control uses the measured XML ingress')
        ingress = ('xml',)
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
    plans = {profile: (append_control(profile)[1] if args.scenario in ('append-field','field-inverse') else HELPER.hashes(source(profile)[1])) for profile in profiles}
    if args.scenario == 'field-inverse':
        for profile in profiles:
            native_initial_cache_control(profile)
    free = shutil.disk_usage(LAB).free
    eligible = free >= SQL.RESERVE + 3*SQL.GIB
    print(json.dumps({'native_invocations':0,'profiles':profiles,'backend':backends,'fixture_commit':pin[2],
                      'scenario':args.scenario,'ingress':ingress,'cases':len(profiles)*len(backends)*len(ingress),
                      'source_files':{profile:len(files) for profile,files in plans.items()},
                      'free_bytes':free,'eligible':eligible}, indent=2), flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible, 'owned target confirmation and disk reserve required')
    root = LAB/('own-eds-'+args.scenario+'-sql-'+uuid.uuid4().hex)
    root.mkdir()
    print(root, flush=True)
    manifest = {'build_info':build,'binary_sha256':args.binary_sha256.lower(),'fixture_commit':pin[2],
                'runner_sha256':HELPER.sha(Path(__file__)),'scenario':args.scenario,'native_invocations':0,'complete':False,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        for backend in backends:
            for route in ingress:
                case_type = AppendFieldCase if args.scenario in ('append-field','field-inverse') else Case
                case = case_type(args,root,backend,(profile,'eds-'+args.scenario+'-lifecycle-'+route,REPO,REPO,{'source':plans[profile]},{'source':plans[profile]},None))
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
                if not OWN.cleanup_complete(case.receipt):
                    print('cleanup not verified; stopping further cases', root/'manifest.json', flush=True)
                    return 1
    manifest['complete'] = True
    SQL.save(root/'manifest.json',manifest)
    print('manifest', root/'manifest.json', HELPER.sha(root/'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
