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
    if family_scope in ('core','reference','all'):
        return total if family_scope == 'core' else reference if family_scope == 'reference' else total + reference
    require(family_scope in ('specialty','expanded'), 'unknown managed Form scope')
    specialty = [
        ('SettingsStorages', 'SettingsStorage', 'CovTemplate', 'OwnSettingsForm', 'DefaultLoadForm', 'DefaultSaveForm'),
        ('FilterCriteria', 'FilterCriterion', 'CovTemplate', 'OwnFilterForm', 'DefaultForm', None),
        ('InformationRegisters', 'InformationRegister', 'CovTemplate', 'OwnInformationForm', 'DefaultRecordForm', 'DefaultListForm'),
        ('AccumulationRegisters', 'AccumulationRegister', 'CovTemplate_Acc', 'OwnBalanceForm', 'DefaultListForm', None),
        ('AccumulationRegisters', 'AccumulationRegister', 'CovRegisterType_Turnovers_Acc', 'OwnTurnoversForm', 'DefaultListForm', None),
        ('AccountingRegisters', 'AccountingRegister', 'CovTemplate_Bk', 'OwnAccountingForm', 'DefaultListForm', None),
        ('AccountingRegisters', 'AccountingRegister', 'CovCorrespondence_true_Bk', 'OwnCorrespondenceForm', 'DefaultListForm', None),
        ('CalculationRegisters', 'CalculationRegister', 'CovTemplate_Calc', 'OwnCalculationRegisterForm', 'DefaultListForm', None),
        ('CalculationRegisters', 'CalculationRegister', 'CovBasePeriod_true_Calc', 'OwnBasePeriodForm', 'DefaultListForm', None),
    ]
    # The new scope exercises roles not present in the original core run.
    total[4] = (*total[4][:4], 'DefaultObjectForm', 'AuxiliaryChoiceForm')
    total[5] = (*total[5][:4], 'DefaultObjectForm', 'AuxiliaryChoiceForm')
    total[6] = (*total[6][:4], 'DefaultForm', None)
    # AccountingRegister owns the exact chart already needed by its recorder
    # graph. Score that same chart instead of adding an unrelated second chart.
    reference[3] = (reference[3][0], reference[3][1], 'CovAccounts', *reference[3][3:])
    return [total[6], *specialty] if family_scope == 'specialty' else total + reference + specialty


def companions(scope):
    if scope not in ('specialty','expanded'):
        return []
    return [
        ('Documents','Document','CovRecorder'),
        ('Documents','Document','CovAccumulationRecorder'),
        ('Documents','Document','CovAccountingRecorder'),
        ('Documents','Document','CovCalculationRecorder'),
        ('ChartsOfAccounts','ChartOfAccounts','CovAccounts'),
        ('ChartsOfCalculationTypes','ChartOfCalculationTypes','CovCalculationTypes'),
        ('AccumulationRegisters','AccumulationRegister','CovUseStandardCommands_false_Acc'),
        ('AccumulationRegisters','AccumulationRegister','CovIncludeHelpInContents_true_Acc'),
        ('AccumulationRegisters','AccumulationRegister','CovEnableTotalsSplitting_true_Acc'),
        ('AccountingRegisters','AccountingRegister','CovDataLockControlMode_Automatic_Bk'),
        ('AccountingRegisters','AccountingRegister','CovEnableTotalsSplitting_true_Bk'),
        ('AccountingRegisters','AccountingRegister','CovIncludeHelpInContents_true_Bk'),
        ('AccountingRegisters','AccountingRegister','CovUseStandardCommands_false_Bk'),
        ('CalculationRegisters','CalculationRegister','CovIncludeHelpInContents_true_Calc'),
        ('CalculationRegisters','CalculationRegister','CovUseStandardCommands_false_Calc'),
    ]


def owner_key(owner_list, kind, owner):
    return kind if sum(item[1]==kind for item in owner_list)==1 else f'{kind}.{owner}'


def source_property(data, property):
    object_node=ET.fromstring(data)[0]
    props=[node for node in object_node if node.tag.rsplit('}',1)[-1]=='Properties']
    require(len(props)==1,'owner Properties missing or ambiguous')
    found=[(node.text or '') for node in props[0] if node.tag.rsplit('}',1)[-1]==property]
    require(len(found)<=1,'duplicate role property')
    return found[0] if found else None


def add_member(data, form, label):
    if b'<ChildObjects/>' in data:
        return replace(data,'<ChildObjects/>',f'<ChildObjects>\r\n\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>',label)
    # The register owners retain their real inline dimensions/resources.
    return replace(data,'\t\t</ChildObjects>',f'\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>',label)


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


def brace_tree(data):
    """Read complete brace text, retaining quoted/atom distinction."""
    s=data.decode('utf-8-sig');at=0
    def ws():
        nonlocal at
        while at<len(s) and s[at].isspace():at+=1
    def read():
        nonlocal at
        ws();require(at<len(s),'unexpected end of brace text')
        if s[at]=='{':
            at+=1;items=[];ws()
            if at<len(s) and s[at]=='}':at+=1;return items
            while True:
                items.append(read());ws();require(at<len(s),'unterminated brace list')
                mark=s[at];at+=1
                if mark=='}':return items
                require(mark==',','invalid brace list delimiter')
        if s[at]=='"':
            at+=1;items=[]
            while at<len(s):
                value=s[at];at+=1
                if value=='"':
                    if at<len(s) and s[at]=='"':at+=1;items.append('"');continue
                    return ''.join(items)
                items.append(value)
            raise RuntimeError('unterminated quoted brace value')
        start=at
        while at<len(s) and s[at] not in ',{}':at+=1
        value=s[start:at].strip();require(bool(value),'empty brace atom')
        return ('atom',value)
    result=read();ws();require(at==len(s),'trailing brace data');return result


def help_entries(snapshot):
    root=brace_tree(SQL.param_plain(snapshot,CACHE_NAMES[1]))
    require(isinstance(root,list) and len(root)==2 and root[0]==('atom','0') and isinstance(root[1],list),'invalid HelpProps envelope')
    def atom(value):
        require(isinstance(value,tuple) and len(value)==2 and value[0]=='atom','invalid HelpProps atom')
        return value[1]
    fields=root[1];require(bool(fields),'empty HelpProps body');count=int(atom(fields[0]));at=1;entries={}
    require(count>=0,'negative HelpProps count')
    for _ in range(count):
        require(at+2<=len(fields),'truncated HelpProps entry')
        key=atom(fields[at]);uuid.UUID(key);n=int(atom(fields[at+1]));at+=2
        require(n>=0 and at+2*n<=len(fields) and key not in entries,'invalid or duplicate HelpProps entry')
        props=[(atom(fields[i]),fields[i+1]) for i in range(at,at+2*n,2)];at+=2*n
        require(len({name for name,_ in props})==n,'duplicate HelpProps property')
        entries[key]=props
    require(at==len(fields),'trailing HelpProps properties');return entries


def expected_role(kind,owner,form,data):
    if kind in ('Report','DataProcessor'):
        fields={'DefaultForm':8,'AuxiliaryForm':8,'DefaultSettingsForm':9,'AuxiliarySettingsForm':9,'DefaultVariantForm':12}
    elif kind=='SettingsStorage':
        fields={'DefaultLoadForm':10,'DefaultSaveForm':11}
    elif kind in ('DocumentJournal','FilterCriterion'):
        fields={'DefaultForm':4}
    elif kind=='InformationRegister':
        fields={'DefaultRecordForm':3,'AuxiliaryRecordForm':3,'DefaultListForm':4,'AuxiliaryListForm':4}
    elif kind in ('AccumulationRegister','AccountingRegister','CalculationRegister'):
        fields={'DefaultListForm':4}
    else:
        fields={'DefaultObjectForm':0,'AuxiliaryObjectForm':0,'DefaultListForm':4,'AuxiliaryListForm':4,'DefaultChoiceForm':5,'AuxiliaryChoiceForm':5}
    qualified=f'{kind}.{owner}.Form.{form}'
    codes=set()
    for prop,code in fields.items():
        reference=source_property(data,prop)
        if reference:
            require(reference==qualified,'authored Form role refers to another identity')
            codes.add(code)
    require(len(codes)<=1,'unmeasured authored role collision')
    return next(iter(codes),None)


class Case(OWN.OwnCase):
    def __init__(self, args, root, backend, profile):
        self.owner_list = owners(profile, args.families)
        self.family_scope = args.families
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

    def authored_seed(self):
        tree = source_tree(self.scaffold)
        public_root = self.read_public('Configuration.xml')
        declared = list(dict.fromkeys([item[:3] for item in self.owner_list]+companions(self.family_scope)))
        def rank(item):
            key = f'<{item[1]}>{item[2]}</{item[1]}>'.encode('utf8')
            position = public_root.find(key)
            require(position >= 0 and public_root.count(key)==1, f'public root lacks exact declaration {item[1]}.{item[2]}')
            return position
        declaration = ''.join(f'\t\t\t<{kind}>{owner}</{kind}>\r\n' for _,kind,owner in sorted(declared, key=rank))
        tree['Configuration.xml'] = replace(tree['Configuration.xml'], '\t\t</ChildObjects>', declaration+'\t\t</ChildObjects>', 'Configuration')
        for folder, kind, owner in declared:
            path = f'{folder}/{owner}.xml'
            data = self.read_public(path)
            if kind == 'DocumentJournal' and self.profile == PROFILES[1]:
                data = replace(data, '<ChildObjects>\r\n\t\t\t<Form>ListForm</Form>\r\n\t\t</ChildObjects>', '<ChildObjects/>', path)
            children = [node for node in ET.fromstring(data)[0] if node.tag.rsplit('}',1)[-1]=='ChildObjects']
            require(len(children)==1 and not any(node.tag.rsplit('}',1)[-1]=='Form' for node in children[0]), f'{path}: retained owner must start without Forms')
            if self.family_scope not in ('specialty','expanded'):
                require(b'<ChildObjects/>' in data, f'{path}: original cohort must start without child objects')
            tree[path] = data
        return tree

    def canonical_seed(self):
        tree=self.authored_seed()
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
            key=owner_key(self.owner_list,kind,owner)
            require(key not in paths,'duplicate selected owner score')
            paths[key] = (parent,desc,body)
            added[parent] = add_member(added[parent],form,parent)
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
            key=owner_key(self.owner_list,kind,owner)
            parent,desc,body = paths[key]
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
                value = replace(added[parent], prior, f'<{default}/>', parent)
                if alternate:
                    target = f'<{alternate}>{kind}.{owner}.Form.{form}</{alternate}>'
                    value = replace(value, f'<{alternate}/>', target, parent)
                descriptor_edit[parent] = value
            del bodyless[body]
        all_scores=frozenset(paths)
        states=[('add',added,True,True,all_scores)]
        if self.family_scope in ('specialty','expanded'):
            # Independently exercise pure role changes, including the measured
            # InformationRegister same-identity pair before changing the code.
            paired=dict(added);alternate_only=dict(added);info_keys=set()
            for folder,kind,owner,form,default,alternate in self.owner_list:
                key=owner_key(self.owner_list,kind,owner);parent,_,_=paths[key]
                qualified=f'{kind}.{owner}.Form.{form}'
                require(default is not None,'expanded owner has no measured role')
                text=replace(added[parent],f'<{default}>{qualified}</{default}>',f'<{default}/>',parent)
                if alternate:
                    text=replace(text,f'<{alternate}/>',f'<{alternate}>{qualified}</{alternate}>',parent)
                if kind=='InformationRegister':
                    info_keys.add(key)
                    paired[parent]=replace(added[parent],'<AuxiliaryRecordForm/>',f'<AuxiliaryRecordForm>{qualified}</AuxiliaryRecordForm>',parent)
                    text=replace(text,'<AuxiliaryListForm/>',f'<AuxiliaryListForm>{qualified}</AuxiliaryListForm>',parent)
                alternate_only[parent]=text
            require(len(info_keys)==1,'one measured InformationRegister alias cohort required')
            states.extend([('pair-record-role',paired,True,True,frozenset(info_keys)),
                           ('role-only-alternate',alternate_only,True,True,all_scores),
                           ('restore-roles',added,True,True,all_scores)])
        states.extend([('edit-body',body_edit,True,True,all_scores),('edit-descriptor',descriptor_edit,True,True,all_scores),('restore',added,True,True,all_scores),('bodyless',bodyless,True,False,all_scores),('restore-body',added,True,True,all_scores),('remove',baseline,False,False,all_scores)])
        return paths,states

    def run_case(self):
        seed = self.canonical_seed()
        baseline_tree = source_tree(seed)
        paths, states = self.form_states(baseline_tree)
        owners_by_key={owner_key(self.owner_list,kind,owner):(kind,owner,form) for _,kind,owner,form,_,_ in self.owner_list}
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
        for label, expected, member, body, expected_scores in states:
            output = self.run/(label+'-source')
            write_tree(output, expected)
            changed = {name for name in prior_source.keys() | expected.keys() if prior_source.get(name) != expected.get(name)}
            changed_scores={kind for kind,group in paths.items() if any(path in changed for path in group)}
            require(changed_scores==expected_scores, f'{label}: coalesced test lost or introduced an owner edit')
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
            role_scores={}
            role_cache=help_entries(applied) if self.family_scope in ('specialty','expanded') else None
            active_names = config_names(applied)
            for kind,(parent,descriptor,body_path) in paths.items():
                identity = identities[kind]
                physical_family[kind] = {'descriptor': identity in active_names, 'body': identity + '.0' in active_names}
                family_scores[kind] = (expected.get(parent)==actual.get(parent)
                    and expected.get(descriptor)==actual.get(descriptor)
                    and expected.get(body_path)==actual.get(body_path)
                    and (descriptor in actual)==member and (body_path in actual)==body
                    and physical_family[kind]['descriptor']==member and physical_family[kind]['body']==body)
                if role_cache is not None:
                    family,owner,form=owners_by_key[kind]
                    code=expected_role(family,owner,form,expected[parent])
                    wanted=None if code is None else [('1',['B',('atom','1')]),('16',['N',('atom',str(code))])]
                    role_pass=role_cache.get(identity)==wanted
                    role_scores[kind]={'expected':code,'exact':role_pass}
                    family_scores[kind] &= role_pass
            current_caches = {name:hashlib.sha256(SQL.param_plain(applied,name)).hexdigest() for name in CACHE_NAMES}
            self.apply(label+'-repeat', applied)
            repeated = self.capture(label+'-repeated')
            repeat = SQL.differences(applied,repeated)
            result = {'state':label,'family_scores':family_scores,'source_diff':source_diff,'delta':delta,
                      'physical_family_presence':physical_family,
                      'measured_role_scores':role_scores,
                      'stage_empty':SQL.stage_empty(applied),'dbnames_exact':OWN.dbnames(baseline)==OWN.dbnames(applied),
                      'cache_hashes':current_caches,'unexpected_si_payload_changes':unexpected_si,
                      'repeat':repeat,'changed_source_paths':sorted(changed),'changed_owner_scores':sorted(changed_scores)}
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


def fixture_plan(profile, scope):
    """Dry-run source generation with no SQL, executable or lab writes."""
    case=object.__new__(Case)
    case.profile=profile;case.family_scope=scope;case.owner_list=owners(profile,scope);case.consumed={}
    case.public=REPO/'tests/fixtures/1c-fixtures/coverage'/profile/'combined/native'
    case.scaffold=REPO/'tests/fixtures/file-infobase'/('empty-xml-8.3.27' if profile==PROFILES[0] else 'empty-xml-8.5.1')
    baseline=case.authored_seed();paths,states=case.form_states(baseline)
    require(len(paths)==len(case.owner_list),'preflight selected-owner census differs')
    prior=baseline
    for label,expected,member,body,selected in states:
        changed={name for name in prior.keys()|expected.keys() if prior.get(name)!=expected.get(name)}
        require({key for key,group in paths.items() if any(path in changed for path in group)}==selected,f'preflight {label}: owner change census differs')
        for folder,kind,owner,form,_,_ in case.owner_list:
            key=owner_key(case.owner_list,kind,owner);parent,descriptor,body_path=paths[key]
            require((descriptor in expected)==member and (body_path in expected)==body,'preflight Form state differs')
            if member:form_identity(expected[descriptor])
            if scope in ('specialty','expanded'):expected_role(kind,owner,form,expected[parent])
        prior=expected
    return {'profile':profile,'seed_files':len(baseline),'source_bytes':sum(len(data) for data in baseline.values()),
            'owner_scores':list(paths),'family_count':len({item[1] for item in case.owner_list}),
            'states':len(states),'per_profile_owner_scores':len(paths)*len(states),
            'fixture_hashes':dict(sorted(case.consumed.items()))}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    parser.add_argument('--backend',choices=('postgres','mssql','all'),default='postgres')
    parser.add_argument('--profile',action='append',choices=PROFILES)
    parser.add_argument('--families',choices=('core','reference','all','specialty','expanded'),default='core',
                        help='core: original seven; reference: five; all: original twelve; specialty: seven families/ten owners; expanded: eighteen families/21 owners')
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
    plans=[fixture_plan(profile,args.families) for profile in profiles]
    selected=plans[0]['owner_scores']
    print(json.dumps({'native_invocations':0,'profiles':profiles,'backends':backends,'fixture_commit':fixture_commit,'family_scope':args.families,'families':selected,'family_count':plans[0]['family_count'],'stages_per_profile':plans[0]['states'],'preflight':[dict((k,v) for k,v in plan.items() if k!='fixture_hashes') for plan in plans],'reserve_bytes':SQL.RESERVE,'peak_allowance':peak,'free_bytes':free,'eligible':free>=SQL.RESERVE+peak}),flush=True)
    if not args.execute:return 0
    require(args.confirm_owned_targets and free>=SQL.RESERVE+peak,'disposable confirmation and reserve required')
    root=LAB/('own-combined-generated-managed-forms-'+uuid.uuid4().hex[:10]);root.mkdir();print(root,flush=True)
    index={'comparison_mode':'own_generated_source_roundtrip','native_invocations':0,'build_info':build,'binary_sha256':args.binary_sha256.lower(),'fixture_commit':fixture_commit,'runner_sha256':sha(Path(__file__)),'family_scope':args.families,'families':selected,'fixture_preflight':plans,'completed':False,'cases':[]}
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
