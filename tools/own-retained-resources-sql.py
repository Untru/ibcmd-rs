"""Own-only backend lifecycle of root resources and separately owned templates.

Use compact, pinned File/native preimages for root resources and the public
generated source donors for the eleven reference-owner Template families.
All configuration I/O is by the sealed own executable. Each database and
its generated sources are disposable; only checked receipts survive.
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
SPEC = importlib.util.spec_from_file_location('resource_custody', Path(__file__).with_name('own-generated-managed-form-sql.py'))
HELPER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HELPER)
OWN, SQL, LAB = HELPER.OWN, HELPER.SQL, HELPER.LAB
REPO, PROFILES = HELPER.REPO, HELPER.PROFILES
require, replace, source_tree, write_tree = HELPER.require, HELPER.replace, HELPER.source_tree, HELPER.write_tree
CONTROL = LAB / 'initial-templates-extended-64befd67c9'
CONTROL_SHA = '764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1'
TEMPLATE_CLASS = '3daea016-69b7-4ed4-9453-127911372fe6'
ROOT_FAMILIES = {'Styles':'Style', 'CommonTemplates':'CommonTemplate',
                 'CommonPictures':'CommonPicture', 'CommonModules':'CommonModule'}


def local(tag):
    return tag.rsplit('}', 1)[-1]


def descriptor(data):
    doc = ET.fromstring(data)
    require(local(doc.tag) == 'MetaDataObject' and len(doc) == 1, 'invalid metadata descriptor')
    obj = doc[0]
    props = [node for node in obj if local(node.tag) == 'Properties']
    require(len(props) == 1, 'metadata descriptor has no unique Properties')
    names = [node.text for node in props[0] if local(node.tag) == 'Name']
    ident = uuid.UUID(obj.attrib['uuid'])
    require(ident.int != 0 and len(names) == 1 and names[0], 'invalid descriptor identity')
    return local(obj.tag), str(ident), names[0]


def registry(snapshot):
    root = HELPER.brace_tree(SQL.registry_plain(snapshot))
    def atom(value):
        require(isinstance(value, tuple) and len(value) == 2 and value[0] == 'atom', 'invalid Registry atom')
        return value[1]
    require(isinstance(root, list) and len(root) == 3 and atom(root[0]) == '4', 'invalid Registry envelope')
    classes, rows = root[1], root[2]
    require(int(atom(classes[0])) == len(classes)-1 and int(atom(rows[0]))*7 == len(rows)-1, 'Registry census differs')
    kinds = [atom(item) for item in classes[1:]]
    result = {}
    for start in range(1, len(rows), 7):
        row = list(rows[start:start+7]); identity = atom(row[0])
        require(identity not in result, 'duplicated Registry identity')
        row[1] = atom(row[1]); row[2] = kinds[int(atom(row[2]))]
        result[identity] = row
    return result


def remove_root_members(initial, members):
    target = dict(initial)
    configuration = target['Configuration.xml']
    for row in members.values():
        tag, name = row['kind'], row['name']
        declaration = f'<{tag}>{name}</{tag}>'.encode('utf8')
        require(configuration.count(declaration) == 1, 'root resource declaration missing or ambiguous')
        matches = [line for line in configuration.splitlines(keepends=True) if line.strip() == declaration]
        require(len(matches) == 1, 'canonical root declaration not on its own line')
        configuration = configuration.replace(matches[0], b'', 1)
        for path in [row['descriptor'], *row['assets']]:
            del target[path]
    target['Configuration.xml'] = configuration
    return target


def root_states(initial, families):
    members = {}
    for path, data in initial.items():
        parts = path.split('/')
        if len(parts) != 2 or parts[0] not in families or not path.endswith('.xml'):
            continue
        kind, ident, name = descriptor(data)
        require(kind == ROOT_FAMILIES[parts[0]] and path == f'{parts[0]}/{name}.xml' and ident not in members, 'unbound root resource')
        prefix = path[:-4] + '/'
        assets = sorted(name for name in initial if name.startswith(prefix))
        require(all(asset.startswith(prefix+'Ext/') for asset in assets), 'unexpected root resource companion')
        members[ident] = {'kind':kind,'name':name,'descriptor':path,'assets':assets,'reference':f'{kind}.{name}'}
    require({row['kind'] for row in members.values()} == {ROOT_FAMILIES[f] for f in families}, 'missing selected root family')
    body_edit, descriptor_edit, bodyless = (dict(initial) for _ in range(3))
    for folder, name, asset, prior, value in (
        ('Styles','CovErpParityStyle','Ext/Style.xml', '#F5F5F5', '#E5F5F5'),
        ('CommonPictures','PictureBoth','Ext/Picture.xml', '<xr:LoadTransparent>false', '<xr:LoadTransparent>true'),
    ):
        if folder in families:
            path = f'{folder}/{name}/{asset}'
            body_edit[path] = replace(initial[path], prior, value, path)
    if 'CommonTemplates' in families:
        path = 'CommonTemplates/ResourceText/Ext/Template.txt'
        body_edit[path] = initial[path] + b'\r\nOwn retained resource edit'
        path = 'CommonTemplates/ResourceBinary/Ext/Template.bin'
        body_edit[path] = initial[path] + b'\x00\x81\x7f'
    if 'CommonModules' in families:
        path = 'CommonModules/CovHandlers/Ext/Module.bsl'
        body_edit[path] = initial[path] + b'\r\n// Own retained module edit\r\n'
    edits = {'Styles':'CovErpParityStyle','CommonTemplates':'ResourceText',
             'CommonPictures':'PictureBoth','CommonModules':'CovHandlers'}
    for folder in families:
        path = f'{folder}/{edits[folder]}.xml'
        descriptor_edit[path] = replace(initial[path], '<Comment/>', '<Comment>Own retained resource edit</Comment>', path)
    for row in members.values():
        for path in row['assets']:
            del bodyless[path]
    absent = remove_root_members(initial, members)
    return members, [('edit-body',body_edit),('restore-body-edit',initial),
                     ('edit-descriptor',descriptor_edit),('restore-descriptor',initial),
                     ('omit-bodies',bodyless),('restore-bodies',initial),
                     ('remove-members',absent),('add-bare-members',bodyless),
                     ('restore-members-bodies',initial)]


class Lifecycle:
    def exercise(self, seed, initial, members, states, root_members, refuses):
        self.receipt['member_identities'] = members
        self.receipt['states'] = []
        self.record()
        db = self.own_db
        self.create(db)
        self.config('own-create', db, 'create', '--create-database', '--locale=en_US')
        self.import_source('initial-import', seed)
        stage = self.capture('initial-staged')
        self.apply('initial-apply', stage)
        baseline = self.capture('baseline')
        require(SQL.stage_empty(baseline), 'initial stage remains')
        exported = self.run/'baseline-export'
        self.export('baseline-export', exported)
        observed = source_tree(exported)
        diffs = sorted(path for path in initial.keys() | observed.keys() if initial.get(path) != observed.get(path))
        self.receipt['initial_differences'] = diffs; self.record()
        require(not diffs, 'initial SQL source differs: '+str(diffs))
        registry_before = registry(baseline)
        other_records = [(ident,row) for ident,row in registry_before.items() if ident not in members]
        initial_active = HELPER.config_names(baseline)
        all_body_rows = {}
        for ident,row in members.items():
            if root_members:
                require(ident in registry_before and ident in initial_active, 'missing original resource identity')
                body_rows = sorted(name for name in initial_active if name.startswith(ident+'.'))
                require(len(body_rows) == int(bool(row['assets'])), 'unexpected root resource physical body census')
            else:
                require(ident not in registry_before and ident not in initial_active, 'new Template identity overlaps baseline')
                body_rows = [ident+'.0']
            all_body_rows[ident] = body_rows
        names_before = SQL.dbnames_payloads(baseline)
        caches_before = {name: hashlib.sha256(SQL.param_plain(baseline,name)).hexdigest() for name in HELPER.CACHE_NAMES}
        before = baseline
        for label, expected in states:
            source = self.run/(label+'-source')
            write_tree(source, expected)
            try:
                self.import_source(label+'-import', source)
            except Exception:
                refused = self.capture(label+'-import-refused')
                delta = SQL.differences(before, refused)
                self.receipt['refused_import'] = {'label':label,'delta':delta,'unchanged':delta['catalog_equal'] and not delta['tables_changed']}
                self.record()
                require(self.receipt['refused_import']['unchanged'], label+': refusal changed database')
                raise
            staged = self.capture(label+'-staged')
            self.stage_change(label+'-stage-delta', before, staged)
            self.apply(label+'-apply', staged)
            applied = self.capture(label+'-applied')
            publication = SQL.differences(before, applied)
            require(publication['catalog_equal'] and not publication['nonservice_tables_changed'], label+': physical schema or nonservice rows changed')
            require(SQL.stage_empty(applied) and SQL.dbnames_payloads(applied) == names_before, label+': stage/DBNames differs')
            actual_registry = registry(applied)
            require([(ident,row) for ident,row in actual_registry.items() if ident not in members] == other_records, label+': unrelated ordered Registry records differ')
            active = HELPER.config_names(applied)
            for ident,row in members.items():
                present = row['descriptor'] in expected
                body = any(path in expected for path in row['assets'])
                require((ident in active) == present and (ident in actual_registry) == present, label+': resource membership differs '+row['reference'])
                expected_bodies = all_body_rows[ident] if body else []
                require(sorted(name for name in active if name.startswith(ident+'.')) == expected_bodies, label+': resource body census differs '+row['reference'])
                if present:
                    if root_members:
                        require(actual_registry[ident] == registry_before[ident], label+': root Registry identity differs')
                    else:
                        record = actual_registry[ident]
                        require(record[1:4] == [row['owner'],TEMPLATE_CLASS,row['name']], label+': owned Template parent/class/name differs')
            output = self.run/(label+'-export')
            self.export(label+'-export', output)
            observed = source_tree(output)
            diffs = sorted(path for path in expected.keys() | observed.keys() if expected.get(path) != observed.get(path))
            cdi = ET.parse(output/'ConfigDumpInfo.xml').getroot()
            cdi_names = {attr for node in cdi.iter() for key,attr in node.attrib.items() if key.lower() == 'name'}
            cdi_exact = all((row['reference'] in cdi_names) == (row['descriptor'] in expected) for row in members.values())
            caches = {name: hashlib.sha256(SQL.param_plain(applied,name)).hexdigest() for name in HELPER.CACHE_NAMES}
            inverse = expected != initial or caches == caches_before
            self.apply(label+'-repeat', applied)
            repeat = self.capture(label+'-repeated')
            repeat_delta = SQL.differences(applied,repeat)
            result = {'label':label,'source_differences':diffs,'member_scores':len(members), 'cdi_exact':cdi_exact,
                      'inverse_caches_exact':inverse,'caches':caches,'publication':publication,'repeat':repeat_delta}
            self.receipt['states'].append(result); self.record()
            require(not diffs and inverse and cdi_exact and repeat_delta['catalog_equal'] and not repeat_delta['tables_changed'], label+': source/inverse/CDI/repeat differs '+str(diffs))
            before = repeat
            if label in refuses:
                bad_label, malformed = refuses[label]
                bad_source = self.run/(bad_label+'-source'); write_tree(bad_source,malformed)
                command = self.config(bad_label+'-import', db, 'config','import',bad_source,accepted=None)
                after = self.capture(bad_label+'-after')
                unchanged = SQL.differences(before,after)
                ok = command.returncode != 0 and unchanged['catalog_equal'] and not unchanged['tables_changed']
                self.receipt.setdefault('refusals',[]).append({'label':bad_label,'exit':command.returncode,'unchanged':ok,'delta':unchanged})
                self.record()
                require(ok,bad_label+': incomplete resource body was admitted or changed the database')
        self.receipt['success'] = True; self.record()


class RootCase(Lifecycle, OWN.OwnCase):
    def run_case(self):
        seed = self.canonical_seed()
        initial = source_tree(seed)
        families = tuple(ROOT_FAMILIES) if self.case == 'root-all' else (self.case.removeprefix('root-'),)
        members, states = root_states(initial, families)
        refuses={}
        if 'CommonPictures' in families:
            malformed=dict(initial);del malformed['CommonPictures/PictureBoth/Ext/Picture.xml']
            require('CommonPictures/PictureBoth/Ext/Picture/Picture.png' in malformed,'fixture picture companion absent')
            refuses['restore-members-bodies']=('incomplete-picture',malformed)
        self.exercise(seed,initial,members,states,True,refuses)
        OWN.verify_frozen_seed(self.source,self.entry)


def owned_members(profile):
    return [item for item in HELPER.owners(profile,'all') if item[1] != 'DocumentJournal']


def owned_states(initial, profile, owner_list, read_public):
    added = dict(initial)
    members = {}
    for folder, kind, name, *_ in owner_list:
        parent = f'{folder}/{name}.xml'
        owner_kind, owner_id, owner_name = descriptor(initial[parent])
        require((owner_kind, owner_name) == (kind, name), 'wrong declaring Template owner')
        template_name = 'OwnResourceTemplate'
        template_type = 'BinaryData' if kind == 'Document' else 'TextDocument'
        donor_name = f'CovTemplateType_{template_type}'
        donor = read_public('CommonTemplates/'+donor_name+'.xml')
        donor_id = descriptor(donor)[1]
        identity = str(uuid.uuid5(uuid.NAMESPACE_URL, f'ibcmd-rs/817/templates/{profile}/{kind}/{name}'))
        xml = replace(donor, f'<CommonTemplate uuid="{donor_id}">', f'<Template uuid="{identity}">', parent)
        xml = replace(xml, '</CommonTemplate>', '</Template>', parent)
        xml = replace(xml, f'<Name>{donor_name}</Name>', f'<Name>{template_name}</Name>', parent)
        added[parent] = replace(initial[parent], '<ChildObjects/>',
                                f'<ChildObjects>\r\n\t\t\t<Template>{template_name}</Template>\r\n\t\t</ChildObjects>', parent)
        path = f'{folder}/{name}/Templates/{template_name}'
        body = path+'/Ext/Template.'+('bin' if template_type == 'BinaryData' else 'txt')
        added[path+'.xml'] = xml
        added[body] = b'\x00\xff\x81\x01' if template_type == 'BinaryData' else b'\xef\xbb\xbfOwn retained template\r\n'
        members[identity] = {'owner':owner_id, 'kind':'Template', 'name':template_name, 'descriptor':path+'.xml',
                             'assets':[body], 'reference':f'{kind}.{name}.Template.{template_name}'}
    require(len(members) == 11, 'incomplete supported owner cohort')
    body_edit, descriptor_edit, bodyless = (dict(added) for _ in range(3))
    for row in members.values():
        body = row['assets'][0]
        path = row['descriptor']
        body_edit[body] = added[body] + (b'\x02\x00' if body.endswith('.bin') else b'Own edit\r\n')
        descriptor_edit[path] = replace(added[path], '<Comment/>', '<Comment>Own retained Template edit</Comment>', path)
        del bodyless[body]
    malformed = dict(added)
    target = next(row['assets'][0] for row in members.values() if row['assets'][0].endswith('.txt'))
    del malformed[target]
    malformed[target[:-4]+'.bin'] = b'\x00\x01\xff'
    states = [('add-members', added), ('edit-body', body_edit), ('edit-descriptor', descriptor_edit),
              ('restore', added), ('omit-bodies', bodyless), ('restore-bodies', added),
              ('remove-members', initial), ('readd-members', added), ('inverse', initial)]
    return members, states, {'restore-bodies':('wrong-template-asset', malformed)}


class OwnerCase(Lifecycle, HELPER.Case):
    def __init__(self,args,root,backend,profile):
        self.owner_list = owned_members(profile)
        self.family_scope = 'all'
        self.public = REPO/'tests/fixtures/1c-fixtures/coverage'/profile/'combined/native'
        self.scaffold = REPO/'tests/fixtures/file-infobase'/('empty-xml-8.3.27' if profile == PROFILES[0] else 'empty-xml-8.5.1')
        self.consumed = {}
        OWN.OwnCase.__init__(self,args,root,backend,(profile,'owned-templates',self.scaffold,self.scaffold,{'source':{}},{'source':{}},None))

    def run_case(self):
        seed = self.canonical_seed()
        initial = source_tree(seed)
        members,states,refusals=owned_states(initial,self.profile,self.owner_list,self.read_public)
        self.receipt['public_source_hashes'] = self.consumed
        self.exercise(seed,initial,members,states,False,refusals)


class FileCase:
    """File lane uses the same authored states and a counts-only data comparator."""
    def __init__(self,args,root,profile,mode,frozen_seed):
        self.args,self.profile,self.mode,self.frozen_seed=args,profile,mode,frozen_seed
        self.run=root/f'file-{profile}-{mode}';self.run.mkdir()
        self.run_id=OWN.path_identity(self.run)
        self.scratch=self.run/'scratch';self.scratch.mkdir();self.scratch_id=OWN.path_identity(self.scratch)
        self.receipt={'profile':profile,'backend':'file','scope':mode,'native_invocations':0,'steps':[],'states':[],'success':False}
        self.owner_list=owned_members(profile);self.family_scope='all'
        self.public=REPO/'tests/fixtures/1c-fixtures/coverage'/profile/'combined/native'
        self.scaffold=REPO/'tests/fixtures/file-infobase'/('empty-xml-8.3.27' if profile==PROFILES[0] else 'empty-xml-8.5.1')
        self.consumed={}
        self.env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
        self.env.update(PATH='',TEMP=str(self.scratch),TMP=str(self.scratch))
        self.record()

    read_public = HELPER.Case.read_public

    def record(self): SQL.save(self.run/'manifest.json',self.receipt)

    def call(self,label,exe,arguments,accepted=(0,)):
        require(exe in (self.args.binary,self.args.compare),'unexpected File executable')
        SQL.reserve()
        argv=[str(exe),*map(str,arguments)]
        result=subprocess.run(argv,cwd=self.scratch,env=self.env,capture_output=True,timeout=900)
        stdout=self.run/(label+'.stdout');stderr=self.run/(label+'.stderr')
        stdout.write_bytes(result.stdout);stderr.write_bytes(result.stderr)
        self.receipt['steps'].append({'label':label,'argv':argv,'exit':result.returncode,
             'stdout_sha256':HELPER.sha(stdout),'stderr_sha256':HELPER.sha(stderr)})
        self.record()
        require(accepted is None or result.returncode in accepted,label+' refused; inspect retained receipt')
        return result

    def operation(self,label,db,arguments,accepted=(0,)):
        return self.call(label,self.args.binary,['infobase',*arguments,'--db-path='+str(db),'--platform='+self.profile,'--data='+str(self.scratch/'candidate-data')],accepted)

    def seed(self):
        if self.mode=='owned':
            tree=HELPER.Case.authored_seed(self)
            path=self.scratch/'authored-seed';write_tree(path,tree)
            return path,tree
        frozen,entry=self.frozen_seed
        OWN.verify_frozen_seed(frozen,entry)
        seed=self.scratch/'frozen-copy';seed.mkdir();image=seed/'1Cv8.1CD'
        shutil.copyfile(frozen/'applied.1CD',image)
        require(HELPER.sha(image)==entry['applied_sha256'],'File copy differs')
        output=self.scratch/'canonical-seed'
        self.operation('export-frozen',seed,['config','export',output])
        require(HELPER.sha(image)==entry['applied_sha256'],'read-only seed copy changed')
        return output,source_tree(output)

    def run_case(self):
        source,authored=self.seed()
        db=self.scratch/'db';db.mkdir();image=db/'1Cv8.1CD'
        self.operation('create',db,['create','--create-database','--locale=en_US'])
        self.operation('initial-import',db,['config','import',source])
        self.operation('initial-apply',db,['config','apply','--dynamic=disable','--force'])
        output=self.scratch/'initial-export';self.operation('initial-export',db,['config','export',output])
        initial=source_tree(output)
        require(initial.keys()==authored.keys() and (self.mode=='owned' or initial==authored),'File initial source census differs')
        baseline=self.scratch/'baseline.1CD';shutil.copyfile(image,baseline)
        require(HELPER.sha(image)==HELPER.sha(baseline),'File baseline copy differs')
        if self.mode=='owned':
            members,states,refuses=owned_states(initial,self.profile,self.owner_list,self.read_public)
        else:
            families=tuple(ROOT_FAMILIES) if self.mode=='root-all' else (self.mode.removeprefix('root-'),)
            members,states= root_states(initial,families);refuses={}
            if 'CommonPictures' in families:
                bad=dict(initial);del bad['CommonPictures/PictureBoth/Ext/Picture.xml']
                require('CommonPictures/PictureBoth/Ext/Picture/Picture.png' in bad,'fixture picture companion absent')
                refuses['restore-members-bodies']=('incomplete-picture',bad)
        self.receipt.update(member_identities=members,baseline_source_hashes=HELPER.hashes(initial),public_source_hashes=self.consumed)
        self.record()
        for label,expected in states:
            src=self.scratch/(label+'-source');write_tree(src,expected)
            before=HELPER.sha(image)
            result=self.operation(label+'-import',db,['config','import',src],accepted=None)
            if result.returncode!=0:
                self.receipt['refused_import']={'label':label,'unchanged':HELPER.sha(image)==before};self.record()
                require(self.receipt['refused_import']['unchanged'],'File import refusal changed image')
                raise RuntimeError(label+' import refused')
            stage=HELPER.sha(image)
            result=self.operation(label+'-apply',db,['config','apply','--dynamic=disable','--force'],accepted=None)
            if result.returncode!=0:
                self.receipt['refused_apply']={'label':label,'unchanged':HELPER.sha(image)==stage};self.record()
                require(self.receipt['refused_apply']['unchanged'],'File apply refusal changed prepared stage')
                raise RuntimeError(label+' apply refused')
            counts=self.call(label+'-preserved-data',self.args.compare,[baseline,image]).stdout.decode('utf8','replace').strip()
            output=self.scratch/(label+'-export');self.operation(label+'-export',db,['config','export',output])
            actual=source_tree(output)
            diffs=sorted(path for path in expected.keys()|actual.keys() if expected.get(path)!=actual.get(path))
            cdi=ET.parse(output/'ConfigDumpInfo.xml').getroot();names={attr for node in cdi.iter() for key,attr in node.attrib.items() if key.lower()=='name'}
            cdi_exact=all((row['reference'] in names)==(row['descriptor'] in expected) for row in members.values())
            applied=HELPER.sha(image);self.operation(label+'-repeat',db,['config','apply','--dynamic=disable','--force'])
            repeat=HELPER.sha(image)==applied
            self.receipt['states'].append({'label':label,'source_differences':diffs,'member_scores':len(members),'cdi_exact':cdi_exact,
                'unchanged_data_counts':counts,'repeat_exact':repeat});self.record()
            require(not diffs and cdi_exact and repeat,label+': File source/CDI/repeat differs '+str(diffs))
            if label in refuses:
                bad_label,bad=refuses[label];bad_source=self.scratch/(bad_label+'-source');write_tree(bad_source,bad)
                result=self.operation(bad_label+'-import',db,['config','import',bad_source],accepted=None)
                unchanged=result.returncode!=0 and HELPER.sha(image)==applied
                self.receipt.setdefault('refusals',[]).append({'label':bad_label,'exit':result.returncode,'unchanged':unchanged});self.record()
                require(unchanged,bad_label+': incomplete body changed File database')
        if self.frozen_seed:OWN.verify_frozen_seed(*self.frozen_seed)
        self.receipt['success']=True;self.record()

    def cleanup(self):
        try:
            if self.frozen_seed:OWN.verify_frozen_seed(*self.frozen_seed)
            guard=subprocess.run([str(SQL.PS),'-NoProfile','-NonInteractive','-Command',OWN.scratch_process_guard_script([self.scratch_id[0]])],capture_output=True,timeout=30)
            require(guard.returncode==0,'File scratch still in use')
            verified,inventory=OWN.scratch_inventory(self.scratch,self.run_id)
            require(verified==self.scratch_id,'File scratch identity changed')
            self.receipt['cleanup']={'inventory':inventory,'free_before':shutil.disk_usage(LAB).free,'removed':False};self.record()
            OWN.remove_verified_scratch(self.scratch,self.run_id,verified)
            self.receipt['cleanup'].update(removed=True,free_after=shutil.disk_usage(LAB).free)
        except Exception as error:
            self.receipt.update(success=False,cleanup_error=str(error))
        self.record()


def frozen(profile):
    manifest = CONTROL/'manifest.json'
    require(HELPER.sha(manifest)==CONTROL_SHA,'immutable root resource control changed')
    return SQL.fixture.control(CONTROL,json.loads(manifest.read_bytes()),profile,'templates-body')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend',choices=('mssql','postgres','file','all'),default='all')
    parser.add_argument('--profile',action='append',choices=PROFILES)
    parser.add_argument('--scope',choices=('all','root','root-all','owned',*ROOT_FAMILIES),default='all')
    parser.add_argument('--binary',required=True,type=Path)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    parser.add_argument('--compare',type=Path,help='sealed counts-only File comparator')
    parser.add_argument('--compare-sha256')
    parser.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'))
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    args = parser.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned laboratory required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed binary hash differs')
    env={key:value for key,value in os.environ.items() if not key.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}; env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build identity differs')
    pin=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pin)==4 and pin[:2]==['160000','commit'],'fixture pin unavailable')
    require(subprocess.check_output(['git','-C',str(REPO/'tests/fixtures/1c-fixtures'),'rev-parse','HEAD'],text=True,timeout=30).strip()==pin[2],'fixture checkout differs')
    args.native27=args.native85=args.binary
    profiles=args.profile or PROFILES; require(len(set(profiles))==len(profiles),'duplicate profile')
    backends=('mssql','postgres') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file() and SQL.PS.is_file(),'MSSQL custody tools unavailable')
        args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items(): require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    else: args.sqlcmd=None
    if 'postgres' in backends: require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    if 'file' in backends:
        require(args.compare and args.compare_sha256,'File comparator hash required')
        args.compare=args.compare.resolve(strict=True)
        require(args.compare.name=='laboratory_preserved_data.exe' and HELPER.sha(args.compare)==args.compare_sha256.lower(),'sealed counts-only File comparator differs')
    modes=['root-all','owned'] if args.scope=='all' else ['root-'+name for name in ROOT_FAMILIES] if args.scope=='root' else ['root-'+args.scope] if args.scope in ROOT_FAMILIES else [args.scope]
    seeds = {profile:frozen(profile) for profile in profiles} if any(mode.startswith('root-') for mode in modes) else {}
    free=shutil.disk_usage(LAB).free; eligible=free>=SQL.RESERVE+3*SQL.GIB
    print(json.dumps({'native_invocations':0,'profiles':profiles,'backends':backends,'scopes':modes,'fixture_commit':pin[2],
                     'cases':len(profiles)*len(backends)*len(modes),'root_files':{p:len(entry['source']) for p,(_,entry) in seeds.items()},
                     'owned_template_families':{p:len(owned_members(p)) for p in profiles},'free_bytes':free,'eligible':eligible},indent=2),flush=True)
    if not args.execute:return 0
    require(args.confirm_owned_targets and eligible,'disposable confirmation and reserve required')
    root=LAB/('own-retained-resources-sql-'+uuid.uuid4().hex);root.mkdir();print(root,flush=True)
    receipt={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'fixture_commit':pin[2],
             'control_manifest_sha256':CONTROL_SHA if seeds else None,'runner_sha256':HELPER.sha(Path(__file__)),
             'native_invocations':0,'complete':False,'cases':[]}
    if 'file' in backends:receipt['comparator_sha256']=args.compare_sha256.lower()
    SQL.save(root/'manifest.json',receipt)
    for profile in profiles:
        for backend in backends:
            for mode in modes:
                if backend=='file': case=FileCase(args,root,profile,mode,seeds.get(profile) if mode!='owned' else None)
                elif mode=='owned': case=OwnerCase(args,root,backend,profile)
                else:
                    folder,entry=seeds[profile]
                    case=RootCase(args,root,backend,(profile,mode,folder,folder,entry,entry,None))
                try: case.run_case()
                except Exception as error: case.receipt.update(success=False,error=str(error));case.record()
                finally: case.cleanup()
                receipt['cases'].append({'profile':profile,'backend':backend,'scope':mode,'success':case.receipt.get('success',False),
                                         'error':case.receipt.get('error'),'cleanup':case.receipt.get('cleanup'),
                                         'receipt_sha256':HELPER.sha(case.run/'manifest.json')})
                SQL.save(root/'manifest.json',receipt)
                clean = (case.receipt.get('cleanup', {}).get('removed') is True
                         if backend == 'file' else OWN.cleanup_complete(case.receipt))
                if not clean:
                    receipt['stopped_reason']='previous owned cleanup not confirmed; no further cases started'
                    SQL.save(root/'manifest.json',receipt)
                    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
                    return 1
    receipt['complete']=True;SQL.save(root/'manifest.json',receipt)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in receipt['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
