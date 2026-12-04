"""Compact own-only combined managed Form lifecycle through SQL.

Source is generated from the checked-out public 1c-fixtures corpus; its
canonical baseline is exported by the same sealed own executable from a
new disposable File database. No native source executable is selected.
Each owner is scored individually and total source, data, schema, registry,
cache and custody invariants must also hold. Dry-run is the default.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import uuid
import xml.etree.ElementTree as ET


HELPER = Path(__file__).with_name('own-retained-registry-sql.py')
# Includes the independently reviewed complete FunctionalOption inverse map
# assertion from 367ed2dae; no custody or executable-admission guard changed.
HELPERS = {HELPER: 'c6aeb7d2f2fb1b4be6df08def7285da0955dfa77ffba1375ce5b2d68d1f25b92',
           HELPER.with_name('native-retained-registry-sql.py'): '0f7ed4f6b52a2f517bd15776986a0a336e227653c2bc68fb562b4b015f854503'}
for path, digest in HELPERS.items():
    if hashlib.sha256(path.read_bytes().replace(b'\r\n', b'\n')).hexdigest() != digest:
        raise RuntimeError('reviewed custody helper differs')
SPEC = importlib.util.spec_from_file_location('owned_sql_custody', HELPER)
OWN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OWN)
SQL = OWN.SQL
LAB = SQL.ROOT
PROFILES = ('8.3.27.2214', '8.5.1.1529')
REPO = Path(__file__).resolve().parent.parent
DONOR = 'Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true'
BUTTON = 'CommonForms/CovBoundButtonCheck_true/Ext/Form.xml'
FORM_ID = '0bea80ba-0214-5714-8e41-451e8bbd69ea'
FORM_NAME = 'CovOwnedScalarButtonCheck_true'
CACHE_NAMES = ('1a621f0f-5568-4183-bd9f-f6ef670e7090.si',
               'c4629235-4823-4320-b8b5-1d08f4c6d612.si',
               'facbfffe-feb2-4d30-8930-a557b185e5c4.si')


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def sha(path):
    return SQL.fixture.sha(path)


def source_tree(root):
    return {p.relative_to(root).as_posix(): p.read_bytes()
            for p in sorted(root.rglob('*')) if p.is_file()
            and p.relative_to(root).as_posix() != 'ConfigDumpInfo.xml'}


def hashes(tree):
    return {name: hashlib.sha256(value).hexdigest() for name, value in tree.items()}


def write_tree(root, tree):
    root.mkdir()
    for name, value in tree.items():
        path = root / name
        require(path.resolve().is_relative_to(root.resolve()), 'source escaped disposable tree')
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(value)


def replace(data, old, new, label):
    raw = old.encode('utf8')
    require(data.count(raw) == 1, f'{label}: expected one exact source occurrence')
    return data.replace(raw, new.encode('utf8'))


def owners(profile, family_scope='core'):
    total = [
        ('Catalogs', 'Catalog', 'CovTemplate', 'OwnCatalogForm', 'DefaultObjectForm', 'DefaultChoiceForm'),
        ('Documents', 'Document', 'CovRecorder', 'OwnDocumentForm', 'DefaultObjectForm', 'DefaultChoiceForm'),
        ('Reports', 'Report', 'CovTemplate', 'OwnReportForm', 'DefaultForm', 'DefaultSettingsForm'),
        ('DataProcessors', 'DataProcessor', 'CovTemplate', 'OwnProcessorForm', 'DefaultForm', 'AuxiliaryForm'),
        ('Tasks', 'Task', 'CovTask', 'OwnTaskForm', None, None),
        ('BusinessProcesses', 'BusinessProcess', 'CovTemplate', 'OwnProcessForm', None, None),
    ]
    total.append(('DocumentJournals', 'DocumentJournal',
                  'CovNavigationJournal' if profile == PROFILES[1] else 'CovTemplate',
                  'ListForm' if profile == PROFILES[1] else 'OwnJournalForm', None, None))
    reference = [
        ('Enums', 'Enum', 'CovTemplate', 'OwnEnumForm', 'DefaultListForm', 'AuxiliaryChoiceForm'),
        ('ExchangePlans', 'ExchangePlan', 'CovTemplate', 'OwnExchangeForm', 'DefaultObjectForm', 'AuxiliaryChoiceForm'),
        ('ChartsOfCharacteristicTypes', 'ChartOfCharacteristicTypes', 'CovTemplate', 'OwnCharacteristicForm', 'DefaultObjectForm', 'AuxiliaryChoiceForm'),
        ('ChartsOfAccounts', 'ChartOfAccounts', 'CovTemplate', 'OwnAccountForm', 'DefaultObjectForm', 'AuxiliaryChoiceForm'),
        ('ChartsOfCalculationTypes', 'ChartOfCalculationTypes', 'CovCalculationTypes', 'OwnCalculationForm', 'DefaultObjectForm', 'AuxiliaryChoiceForm'),
    ]
    return total if family_scope == 'core' else reference if family_scope == 'reference' else total + reference


def form_identity(source):
    root = ET.fromstring(source)
    require(root.tag.rsplit('}', 1)[-1] == 'MetaDataObject' and len(root) == 1, 'invalid authored Form descriptor')
    descriptor = root[0]
    require(descriptor.tag.rsplit('}', 1)[-1] == 'Form', 'authored descriptor is not a Form')
    identity = uuid.UUID(descriptor.attrib['uuid'])
    require(identity.int != 0, 'nil authored Form identity')
    return str(identity)


def config_names(snapshot):
    tables = [rows for name, rows in snapshot['tables'].items() if name.lower() == 'config']
    require(len(tables) == 1, 'missing or ambiguous Config table')
    return {str({key.lower(): value for key, value in row.items()}['filename']).lower() for row in tables[0]}


class Case(OWN.OwnCase):
    def __init__(self, args, root, backend, profile):
        self.owner_list = owners(profile, args.families)
        self.public = REPO/'tests/fixtures/1c-fixtures/coverage'/profile/'combined/native'
        scaffold = REPO/'tests/fixtures/file-infobase'/('empty-xml-8.3.27' if profile == PROFILES[0] else 'empty-xml-8.5.1')
        super().__init__(args, root, backend,
                         (profile, 'combined-managed-forms', scaffold, scaffold,
                          {'source': {}}, {'source': {}}, None))
        self.scaffold = scaffold
        self.consumed = {}

    def read_public(self, path):
        source = self.public/path
        data = source.read_bytes()
        self.consumed[path] = hashlib.sha256(data).hexdigest()
        return data

    def canonical_seed(self):
        tree = source_tree(self.scaffold)
        public_root = self.read_public('Configuration.xml')
        def rank(item):
            key = ('<'+item[1]+'>').encode('utf8')
            position = public_root.find(key)
            require(position >= 0, f'public root lacks declared owner family {item[1]}')
            return position
        declaration = ''.join(f'\t\t\t<{kind}>{owner}</{kind}>\r\n' for _,kind,owner,_,_,_ in sorted(self.owner_list, key=rank))
        tree['Configuration.xml'] = replace(tree['Configuration.xml'], '\t\t</ChildObjects>', declaration+'\t\t</ChildObjects>', 'Configuration')
        for folder, kind, owner, form, _, _ in self.owner_list:
            path = f'{folder}/{owner}.xml'
            data = self.read_public(path)
            if kind == 'DocumentJournal' and self.profile == PROFILES[1]:
                data = replace(data, '<ChildObjects>\r\n\t\t\t<Form>ListForm</Form>\r\n\t\t</ChildObjects>', '<ChildObjects/>', path)
            require(b'<ChildObjects/>' in data, f'{path}: retained owner must start without child objects')
            tree[path] = data
        self.receipt['authored_seed_hashes'] = hashes(tree)
        source = self.run/'authored-seed'
        write_tree(source, tree)
        image = self.run/'seed-file'
        args = ['--db-path='+str(image), '--platform='+self.profile, '--data='+str(self.run/'seed-data')]
        self.call('own-create-file-seed', [self.args.binary, 'infobase', 'create', '--create-database', *args], own=True)
        self.call('own-import-file-seed', [self.args.binary, 'infobase', 'config', 'import', source, *args], own=True)
        self.call('own-apply-file-seed', [self.args.binary, 'infobase', 'config', 'apply', '--dynamic=disable', '--force', *args], own=True)
        output = self.run/'canonical-seed'
        self.call('own-export-file-seed', [self.args.binary, 'infobase', 'config', 'export', output, *args], own=True)
        canonical = source_tree(output)
        require(set(tree) == set(canonical), 'canonical File seed lost or added source files')
        self.receipt['canonical_seed_hashes'] = hashes(canonical)
        self.receipt['canonicalized_seed_paths'] = sorted(name for name in tree if tree[name] != canonical[name])
        self.record()
        return output

    def form_states(self, baseline):
        added = dict(baseline)
        paths = {}
        donor = self.read_public(DONOR+'.xml')
        button = self.read_public(BUTTON)
        for index,(folder,kind,owner,form,default,_) in enumerate(self.owner_list):
            if form is None:
                continue
            parent = f'{folder}/{owner}.xml'
            desc = f'{folder}/{owner}/Forms/{form}.xml'
            body = f'{folder}/{owner}/Forms/{form}/Ext/Form.xml'
            paths[kind] = (parent,desc,body)
            added[parent] = replace(added[parent], '<ChildObjects/>', f'<ChildObjects>\r\n\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>', parent)
            if default:
                added[parent] = replace(added[parent], f'<{default}/>', f'<{default}>{kind}.{owner}.Form.{form}</{default}>', parent)
            if kind == 'DocumentJournal' and self.profile == PROFILES[1]:
                added[desc] = self.read_public(desc)
                added[body] = self.read_public(body)
                continue
            descriptor = replace(donor, FORM_ID, f'817af500-0000-4000-8000-{index+1:012x}', desc)
            descriptor = replace(descriptor, FORM_NAME, form, desc)
            if kind in ('Report','DataProcessor'):
                descriptor = replace(descriptor, '\t\t</Properties>', '\t\t\t<ExtendedPresentation/>\r\n\t\t</Properties>', desc)
            added[desc] = descriptor
            if kind in ('Catalog','Document'):
                value = self.read_public(DONOR+'/Ext/Form.xml')
                value = replace(value, 'CatalogObject.CovObservedOwner', f'{kind}Object.{owner}', body)
                if kind == 'Document':
                    value = replace(value, '\t<UseForFoldersAndItems>Items</UseForFoldersAndItems>\r\n', '\t<AutoTime>CurrentOrLast</AutoTime>\r\n\t<UsePostingMode>Auto</UsePostingMode>\r\n\t<RepostOnWrite>true</RepostOnWrite>\r\n', body)
                added[body] = value
            else:
                added[body] = button
        body_edit = dict(added)
        descriptor_edit = dict(added)
        bodyless = dict(added)
        for folder,kind,owner,form,default,alternate in self.owner_list:
            if form is None:
                continue
            parent,desc,body = paths[kind]
            if kind == 'DocumentJournal' and self.profile == PROFILES[1]:
                body_edit[body] = replace(added[body], '<AutoRefresh>false</AutoRefresh>', '<AutoRefresh>true</AutoRefresh>', body)
            else:
                body_edit[body] = replace(added[body], '\t\t\t<Check>true</Check>\r\n', '', body)
            descriptor_edit[body] = body_edit[body]
            descriptor_edit[desc] = replace(added[desc], '<IncludeHelpInContents>false', '<IncludeHelpInContents>true', desc)
            if kind in ('Report','DataProcessor'):
                descriptor_edit[desc] = replace(descriptor_edit[desc], '<ExtendedPresentation/>', '<ExtendedPresentation>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>Combined form presentation</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</ExtendedPresentation>', desc)
            if default:
                prior = f'<{default}>{kind}.{owner}.Form.{form}</{default}>'
                target = f'<{alternate}>{kind}.{owner}.Form.{form}</{alternate}>'
                value = replace(added[parent], prior, f'<{default}/>', parent)
                descriptor_edit[parent] = replace(value, f'<{alternate}/>', target, parent)
            del bodyless[body]
        return paths, [('add',added,True,True),('edit-body',body_edit,True,True),('edit-descriptor',descriptor_edit,True,True),('restore',added,True,True),('bodyless',bodyless,True,False),('restore-body',added,True,True),('remove',baseline,False,False)]

    def run_case(self):
        seed = self.canonical_seed()
        baseline_tree = source_tree(seed)
        paths, states = self.form_states(baseline_tree)
        identities = {kind: form_identity(states[0][1][descriptor]) for kind, (_, descriptor, _) in paths.items()}
        require(len(set(identities.values())) == len(paths), 'authored Form identities overlap')
        self.receipt['used_public_hashes'] = dict(sorted(self.consumed.items()))
        self.receipt['family_paths'] = paths
        self.receipt['family_scope'] = self.args.families
        self.receipt['form_identities'] = identities
        self.receipt['lifecycle'] = []
        self.record()
        db = self.own_db
        self.create(db)
        self.config('own-create', db, 'create', '--create-database', '--locale=en_US')
        self.import_source('own-initial-import', seed)
        stage = self.capture('initial-staged')
        self.apply('own-initial-apply', stage)
        baseline = self.capture('baseline')
        require(SQL.stage_empty(baseline), 'initial stage not empty')
        baseline_out = self.run/'baseline-sql-export'
        self.export('own-initial-export', baseline_out)
        require(source_tree(baseline_out) == baseline_tree, 'initial SQL XML differs from own canonical File seed')
        initial_caches = {name: hashlib.sha256(SQL.param_plain(baseline,name)).hexdigest() for name in CACHE_NAMES}
        before = baseline
        prior_source = baseline_tree
        for label, expected, member, body in states:
            output = self.run/(label+'-source')
            write_tree(output, expected)
            changed = {name for name in prior_source.keys() | expected.keys() if prior_source.get(name) != expected.get(name)}
            require(all(any(path in changed for path in group) for group in paths.values()), f'{label}: coalesced test lost a family edit')
            self.import_source(label+'-import', output)
            staged = self.capture(label+'-staged')
            self.stage_change(label+'-stage-delta', before, staged)
            self.apply(label+'-apply', staged)
            applied = self.capture(label+'-applied')
            actual_dir = self.run/(label+'-sql-export')
            self.export(label+'-export', actual_dir)
            actual = source_tree(actual_dir)
            delta = SQL.differences(baseline,applied)
            unexpected_si = sorted(name for name, _ in delta['service_payload_changes']['params']
                                   if name.endswith('.si') and name not in CACHE_NAMES)
            source_diff = sorted(name for name in expected.keys()|actual.keys() if expected.get(name)!=actual.get(name))
            family_scores = {}
            physical_family = {}
            active_names = config_names(applied)
            for kind,(parent,descriptor,body_path) in paths.items():
                identity = identities[kind]
                physical_family[kind] = {'descriptor': identity in active_names, 'body': identity + '.0' in active_names}
                family_scores[kind] = (expected.get(parent)==actual.get(parent)
                    and expected.get(descriptor)==actual.get(descriptor)
                    and expected.get(body_path)==actual.get(body_path)
                    and (descriptor in actual)==member and (body_path in actual)==body
                    and physical_family[kind]['descriptor']==member and physical_family[kind]['body']==body)
            current_caches = {name:hashlib.sha256(SQL.param_plain(applied,name)).hexdigest() for name in CACHE_NAMES}
            self.apply(label+'-repeat', applied)
            repeated = self.capture(label+'-repeated')
            repeat = SQL.differences(applied,repeated)
            result = {'state':label,'family_scores':family_scores,'source_diff':source_diff,'delta':delta,
                      'physical_family_presence':physical_family,
                      'stage_empty':SQL.stage_empty(applied),'dbnames_exact':OWN.dbnames(baseline)==OWN.dbnames(applied),
                      'cache_hashes':current_caches,'unexpected_si_payload_changes':unexpected_si,
                      'repeat':repeat,'changed_source_paths':sorted(changed)}
            if label=='remove':result['inverse_caches_exact']=current_caches==initial_caches
            result['passed'] = (all(family_scores.values()) and not source_diff and result['stage_empty'] and result['dbnames_exact']
                                and delta['catalog_equal'] and not delta['nonservice_tables_changed'] and repeat['catalog_equal']
                                and not repeat['tables_changed'] and not unexpected_si and result.get('inverse_caches_exact',True))
            self.receipt['lifecycle'].append(result)
            self.record()
            print(self.backend,self.profile,label,'PASS' if result['passed'] else 'DIFFER',flush=True)
            before = repeated
            prior_source = expected
        # Every selected family gets its own malformed-source refusal on the
        # settled baseline. No valid edited source is silently substituted.
        # The complete DB census must remain unchanged after the refusal.
        populated = states[0][1]
        self.receipt['negative_families'] = {}
        for kind, (_, _, body_path) in paths.items():
            malformed = dict(populated)
            malformed[body_path] = b'<Form'
            source = self.run/('invalid-'+kind)
            write_tree(source, malformed)
            refused = self.config('invalid-'+kind+'-import', db, 'config', 'import', source, accepted=None)
            after_refusal = self.capture('invalid-'+kind+'-after')
            delta = SQL.differences(before, after_refusal)
            unchanged = delta['catalog_equal'] and not delta['tables_changed']
            self.receipt['negative_families'][kind] = {'exit':refused.returncode,'unchanged':unchanged,'delta':delta}
            self.record()
            require(refused.returncode != 0 and unchanged, f'{kind}: malformed source was not refused before stage mutation')
        require(all(sha(self.public/name)==digest for name,digest in self.consumed.items()), 'public source fixture drift')
        self.receipt['success'] = all(r['passed'] for r in self.receipt['lifecycle'])
        self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    parser.add_argument('--backend',choices=('postgres','mssql','all'),default='postgres')
    parser.add_argument('--profile',action='append',choices=PROFILES)
    parser.add_argument('--families',choices=('core','reference','all'),default='core',
                        help='core: original seven; reference: five reference-layout owners; all: all twelve')
    parser.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'))
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    args=parser.parse_args()
    require(os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:', 'owned F laboratory required')
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name.lower().startswith('ibcmd-rs') and args.binary.suffix.lower()=='.exe' and sha(args.binary)==args.binary_sha256.lower(), 'sealed candidate required')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],timeout=30,env=env))
    require(build.get('commit')==args.commit and build.get('dirty') is False,'sealed commit identity required')
    pointer=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pointer)==4 and pointer[:2]==['160000','commit'],'fixture gitlink is not pinned')
    fixtures=REPO/'tests/fixtures/1c-fixtures'
    fixture_commit=subprocess.check_output(['git','-C',str(fixtures),'rev-parse','HEAD'],text=True,timeout=30).strip()
    require(fixture_commit==pointer[2],'checked out public fixture commit differs from gitlink')
    args.native27=args.native85=args.binary
    backends=('postgres','mssql') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd is not None and args.sqlcmd.is_file() and SQL.PS.is_file(),'MSSQL custody tools unavailable')
        args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items():require(sha(LAB/name)==digest,'MSSQL helper changed')
    else:args.sqlcmd=None
    if 'postgres' in backends:require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PG unavailable')
    profiles=args.profile or PROFILES
    for profile in profiles:require((REPO/'tests/fixtures/1c-fixtures/coverage'/profile/'combined/native').is_dir(),'public fixture profile unavailable')
    peak=3*SQL.GIB
    free=shutil.disk_usage(LAB).free
    selected=[kind for _,kind,_,form,_,_ in owners(PROFILES[0], args.families) if form]
    print(json.dumps({'native_invocations':0,'profiles':profiles,'backends':backends,'fixture_commit':fixture_commit,'family_scope':args.families,'families':selected, 'stages_per_profile':7,'reserve_bytes':SQL.RESERVE,'peak_allowance':peak,'free_bytes':free,'eligible':free>=SQL.RESERVE+peak}),flush=True)
    if not args.execute:return 0
    require(args.confirm_owned_targets and free>=SQL.RESERVE+peak,'disposable confirmation and reserve required')
    root=LAB/('own-combined-generated-managed-forms-'+uuid.uuid4().hex[:10]);root.mkdir();print(root,flush=True)
    index={'comparison_mode':'own_generated_source_roundtrip','native_invocations':0,'build_info':build,'binary_sha256':args.binary_sha256.lower(),'fixture_commit':fixture_commit,'runner_sha256':sha(Path(__file__)),'family_scope':args.families,'families':selected,'completed':False,'cases':[]}
    SQL.save(root/'manifest.json',index)
    for backend in backends:
        for profile in profiles:
            case=Case(args,root,backend,profile)
            try:case.run_case()
            except Exception as error:
                case.receipt['error']=str(error);case.receipt['success']=False;case.record()
            finally:case.cleanup()
            index['cases'].append({'backend':backend,'profile':profile,'success':case.receipt.get('success',False),'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],'manifest_sha256':sha(case.run/'manifest.json')})
            SQL.save(root/'manifest.json',index)
    index['completed']=True;SQL.save(root/'manifest.json',index);print('manifest',sha(root/'manifest.json'),flush=True)
    return 0 if all(c['success'] for c in index['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
