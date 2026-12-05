"""Own-only compact, populated-main MSSQL fixture control for #817.

Uses the approved F-local physical database custody helpers but the sealed
ibcmd-rs for every configuration operation. No extension seed, native
platform, authentication/security changes or new .ps1 helper. The fixture
main is nonempty; its extension registry and separator inventory are empty.
"""
import argparse
import copy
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

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location('bundle', Path(__file__).with_name('own-mssql-extension-bundle.py'))
BUNDLE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(BUNDLE)
PG, PHYS, UPDATE, OWN, SQL, HELPER, LAB = BUNDLE.PG, BUNDLE.PHYS, BUNDLE.UPDATE, BUNDLE.OWN, BUNDLE.SQL, BUNDLE.HELPER, BUNDLE.LAB
require = BUNDLE.require
REPO = Path(__file__).resolve().parents[1]
PROFILES = ('8.3.27.2214', '8.5.1.1529')
PIN = '0b42ad11c12cbeda47e11495a2dfcabd8171ac9f'
MANIFESTS = dict(zip(PROFILES, ('dfd471f0bd62a5f8a41ee0873712aa9ad6b97f537d3daacb761fab8f384d840f',
                               '8de8e978b247fe70677d850bd6312d472e79c8f0cd2867d5af0dd05c82229913'), strict=True))
NATIVE_ORDER_MANIFESTS = dict(zip(PROFILES, ('c2c8a24ef0116a082eda4e013a934d8aeaed2f6d7961cf2ffec1ad5b530aa7c5',
                                            '3c0fd4e27e4a31eafce693cf8e6481b23dfa99638f230fccf572176d8b57b615'), strict=True))
MD = '{http://v8.1c.ru/8.3/MDClasses}'
BASE_PATHS = {'Configuration.xml','Languages/Русский.xml','InformationRegisters/CovAdoptedRegister.xml',
              'Enums/CovExternalEnum.xml','Catalogs/CovBase.xml','Catalogs/CovAdoptedType.xml',
              'Catalogs/CovExternalCatalog.xml','Constants/CovAdoptedConstant.xml'}
FOLDERS = {'Language':'Languages','InformationRegister':'InformationRegisters','Enum':'Enums',
           'Catalog':'Catalogs','Constant':'Constants'}
EXTENSION = 'CovCombined'
RESERVE = 40 * 2**30
PEAK = 3 * 2**30
MISSING_INFO = "[ERROR] Операция не может быть выполнена, так как расширение конфигурации 'CovCombined' не найдено.\n"
CREATE_REFUSAL = 'Команда `infobase config extension create` не поддерживается в этой версии ibcmd-rs (планируется в следующих)\n'
IMPORT_START = '[INFO] Импорт конфигурации из XML...\n'
IMPORT_REFUSAL = '[ERROR] extension writes require --cluster-id\n[ERROR] Импорт конфигурации из XML завершен с ошибкой\n'
APPLY_START = '[INFO] Обновление конфигурации базы данных...\n'
APPLY_REFUSAL = '[ERROR] extension writes require --cluster-id\n[ERROR] Обновление конфигурации базы данных завершено с ошибкой\n'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def one(node, tag):
    members = node.findall(MD + tag)
    require(len(members)==1, 'missing or duplicate metadata '+tag)
    return members[0]


def identity(value):
    parsed = uuid.UUID(value)
    require(parsed.int != 0 and str(parsed)==value, 'unbound metadata identity')
    return value


def xml(data):
    return PG.xml_document(data)[0]


def semantic(node, scopes):
    # Preserve every scalar, attribute, namespace, child order and nonwhite
    # mixed text. Discard only layout indentation between elements.
    text = node.text or ''
    if len(node) and PG.whitespace(text): text = ''
    tail = node.tail or ''
    if PG.whitespace(tail): tail = ''
    return (node.tag, tuple(sorted(node.attrib.items())), tuple(sorted(scopes[node].items())), text, tail,
            tuple(semantic(child,scopes) for child in node))


def bind_tree(path):
    """Read exact regular files with their original directory/file custody."""
    root = OWN.path_identity(path)
    require(root[0]==path.absolute() and path.is_dir(),'fixture source is redirected')
    directories, identities, files = {}, {}, {}
    pending = [path]
    while pending:
        directory = pending.pop()
        saved = OWN.path_identity(directory)
        require(saved[0].is_relative_to(root[0]),'fixture directory escaped its root')
        directories[directory.relative_to(path).as_posix()] = saved
        for child in directory.iterdir():
            bound = OWN.path_identity(child)
            require(bound[0].parent==saved[0],'fixture member redirected')
            if child.is_dir(): pending.append(child)
            else:
                require(child.is_file(),'nonordinary fixture member')
                relative=child.relative_to(path).as_posix()
                files[relative]=child.read_bytes(); identities[relative]=bound
                require(OWN.path_identity(child)==bound,'fixture file changed during read')
        require(OWN.path_identity(directory)==saved,'fixture directory changed during read')
    require(OWN.path_identity(path)==root,'fixture root changed during read')
    return dict(path=path,root=root,directories=directories,identities=identities,files=files)


def metadata_identities(source, profile):
    require(set(source)==BASE_PATHS,'wrong compact base file census')
    dialect = '2.20' if profile==PROFILES[0] else '2.21'
    ids, declared, top, separators = {}, None, [], []
    def visit(node, parent=None):
        require(node.tag.startswith(MD) and set(node.attrib)=={'uuid'},'unclassified metadata identity')
        kind=node.tag[len(MD):]
        name=one(one(node,'Properties'),'Name').text
        require(name and '.' not in name,'invalid metadata name')
        full=(parent+'.' if parent else '')+kind+'.'+name
        uid=identity(node.attrib['uuid'])
        require(full not in ids and all(val[0]!=uid for val in ids.values()),'duplicate source identity')
        ids[full]=(uid,parent)
        if kind=='CommonAttribute' and one(one(node,'Properties'),'DataSeparation').text=='Separate':
            separators.append(name)
        groups=node.findall(MD+'ChildObjects')
        require(len(groups)<=1,'duplicate child collection')
        if groups and kind!='Configuration':
            for child in groups[0]: visit(child,full)
        return kind,name
    for path,data in source.items():
        root=xml(data)
        require(root.tag==MD+'MetaDataObject' and root.attrib=={'version':dialect} and len(root)==1,'wrong source XML dialect')
        kind,name=visit(root[0])
        if path=='Configuration.xml':
            require(kind=='Configuration','wrong main root')
            nodes=one(root[0],'ChildObjects')
            declared=[(child.tag[len(MD):],child.text) for child in nodes]
            require(all(child.tag.startswith(MD) and not child.attrib and len(child)==0 for child in nodes),'wrong root child list')
        else:
            require(kind in FOLDERS and path==FOLDERS[kind]+'/'+name+'.xml','descriptor path/name differs')
            top.append((kind,name))
    require(declared is not None and len(declared)==len(top) and set(declared)==set(top) and len(top)==7,'source hierarchy differs from configuration')
    return ids,separators


def archived_order(fixtures,profile):
    # The extension fixture generator appends child entries across families.
    # Derive the only admitted lexical grouping from the archived, independent
    # same-profile native combined Configuration.xml, not our output.
    directory=fixtures/'coverage'/profile/'combined'
    manifest=directory/'manifest.json'; source=directory/'native/Configuration.xml'
    manifest_id=OWN.path_identity(manifest); source_id=OWN.path_identity(source)
    require(manifest_id[0]==manifest.absolute() and source_id[0]==source.absolute(),'native order archive redirected')
    raw=manifest.read_bytes(); require(digest(raw)==NATIVE_ORDER_MANIFESTS[profile],'native order manifest pin differs')
    proof=json.loads(raw)
    require(proof['evidence']['status']=='platform_proven' and proof['evidence']['platform_version']==profile,'wrong native order evidence')
    variant=[v for v in proof['variants'] if v['name']=='configuration' and v['status']=='platform_proven']
    require(len(variant)==1,'missing native root order variant')
    files=[entry for entry in variant[0]['files'] if entry['path']=='Configuration.xml']
    data=source.read_bytes(); require(len(files)==1 and files[0]['sha256']==digest(data) and files[0]['size']==len(data),'native root order artifact differs')
    require(OWN.path_identity(manifest)==manifest_id and OWN.path_identity(source)==source_id,'native order archive changed while reading')
    root=xml(data); dialect='2.20' if profile==PROFILES[0] else '2.21'
    require(root.tag==MD+'MetaDataObject' and root.attrib=={'version':dialect} and len(root)==1 and root[0].tag==MD+'Configuration','wrong native root shape')
    group=one(root[0],'ChildObjects'); tags=[child.tag[len(MD):] for child in group if child.tag.startswith(MD) and child.tag[len(MD):] in FOLDERS]
    order=[]
    for kind in tags:
        if not order or order[-1]!=kind:
            require(kind not in order,'native root family not contiguous'); order.append(kind)
    require(set(order)==set(FOLDERS),'native root order lacks one fixture family')
    return dict(fixtures=fixtures,profile=profile,manifest_identity=manifest_id,source_identity=source_id,
                manifest_sha256=digest(raw),source_sha256=digest(data),order=tuple(order))


def fixture_witness(fixtures, profile):
    require(profile in PROFILES,'unmeasured fixture profile')
    directory=fixtures/'coverage'/profile/'extensions/combined-real-world'
    proof=directory/'manifest.json'; proof_identity=OWN.path_identity(proof)
    require(proof_identity[0]==proof.absolute() and proof.is_file(),'unbound fixture manifest')
    raw=proof.read_bytes(); require(digest(raw)==MANIFESTS[profile],'fixture manifest pin differs')
    manifest=json.loads(raw)
    require(manifest['evidence']['platform_version']==profile and manifest['evidence']['status']=='platform_proven','wrong historical source profile')
    base=bind_tree(directory/'input/base'); extension=bind_tree(directory/'input/additions')
    require(len(extension['files'])==55 and 'Configuration.xml' in extension['files'],'wrong extension source fixture census')
    extension_root=xml(extension['files']['Configuration.xml'])
    require(extension_root.tag==MD+'MetaDataObject' and len(extension_root)==1 and extension_root[0].tag==MD+'Configuration' and one(one(extension_root[0],'Properties'),'Name').text==EXTENSION,'wrong extension source fixture name')
    ids,separators=metadata_identities(base['files'],profile)
    require(not separators,'compact fixture base unexpectedly separates data')
    return dict(base=base,extension=extension,identities=ids,separator_names=separators,
                proof_path=proof,proof_identity=proof_identity,proof_sha256=digest(raw),archive=archived_order(fixtures,profile))


def verify_witness(witness):
    require(OWN.path_identity(witness['proof_path'])==witness['proof_identity'] and digest(witness['proof_path'].read_bytes())==witness['proof_sha256'],'fixture proof changed')
    for key in ('base','extension'):
        require(bind_tree(witness[key]['path'])==witness[key], 'fixture source or custody changed: '+key)
    archive=witness['archive']; require(archived_order(archive['fixtures'],archive['profile'])==archive,'native order witness changed')


def compare_source(expected, output, root_order=None):
    require(set(output)==set(expected),'exported source file census differs')
    exact=0; hashes={}; grouped=False
    for path, original in sorted(expected.items()):
        actual=output[path]
        actual_xml,actual_scopes=PG.xml_document(actual)
        source_xml,source_scopes=PG.xml_document(original)
        if path=='Configuration.xml' and root_order is not None:
            require(len(root_order)==len(FOLDERS) and set(root_order)==set(FOLDERS),'unbound archived family order')
            group=one(source_xml[0],'ChildObjects'); children=list(group)
            rank={MD+kind:index for index,kind in enumerate(root_order)}
            require(all(child.tag in rank and not child.attrib and len(child)==0 for child in children),'unclassified root family')
            # Python sort is stable: do not normalize names within families.
            projected=sorted(children,key=lambda child:rank[child.tag]); grouped=projected!=children
            group[:]=projected
        require(semantic(actual_xml,actual_scopes)==semantic(source_xml,source_scopes), 'source XML semantics differ: '+path)
        exact+=int(actual==original)
        hashes[path]={'source_sha256':digest(original),'export_sha256':digest(actual)}
    return dict(files=len(expected),exact_bytes=exact,complete_semantics=True,configuration_child_grouping=grouped,hashes=hashes)


def check_identity_versions(expected, cdi, stored):
    identities, versions=cdi
    require(set(identities)==set(versions)==set(expected),'ConfigDumpInfo identity census differs')
    for name,(uid,parent) in expected.items():
        binding=stored.get(uid.lower())
        require(identities[name]==(uid,parent,binding is not None) and versions[name]==binding,
                'ConfigDumpInfo descriptor identity/parent/version differs: '+name)
        require(parent is not None or binding is not None,'root or standalone descriptor lacks stored generation')


def aggregate_reserve():
    require(shutil.disk_usage(LAB).free>=RESERVE+PEAK and shutil.disk_usage('C:/').free>=23*2**30,'aggregate F/C reserve insufficient')


class Case(BUNDLE.Case):
    def __init__(self,args,root,root_identity,witness):
        transfer={'proof':{'fixture_pin':PIN,'manifest_sha256':witness['proof_sha256'],
                           'source_hashes':{path:digest(data) for path,data in witness['base']['files'].items()}},
                  'expected':{},'sha':None}
        super().__init__(args,root,root_identity,transfer,PEAK)
        self.witness=witness
        self.allowed_executables=frozenset(p.resolve(strict=True) for p in (args.binary,args.sqlcmd,SQL.PS))
        self.binary_identity=OWN.path_identity(args.binary)
        self.binary_stat=(args.binary.stat().st_size,args.binary.stat().st_mtime_ns)
        self.receipt.update(scope='own_nonempty_main_fixture_mssql',extension_registry_seeded=False,
                            native_invocations=0,native_xml_byte_parity_claimed=False,fixture_pin=PIN)
        self.receipt['source_order_proof']={key:witness['archive'][key] for key in ('manifest_sha256','source_sha256','order')}

    def seed(self,initial):
        raise RuntimeError('fixture main runner never seeds an extension registry')

    def call(self,label,argv,**kwargs):
        if not kwargs.get('cleanup'):
            aggregate_reserve()
            info=self.args.binary.stat()
            require(OWN.path_identity(self.args.binary)==self.binary_identity and (info.st_size,info.st_mtime_ns)==self.binary_stat,'sealed executable identity changed')
        return super().call(label,argv,**kwargs)

    def compare_export(self,label,before):
        path=self.run/(label+'-output'); require(PHYS.absent(path),'output already exists')
        baseline={p.name for p in self.run.iterdir()}; bound=None
        try:
            self.export(label,path)
            observed=OWN.path_identity(path)
            expected=self.witness['base']['files']
            tree,actual=PG.read_output(path,self.case_identity,set(expected)|{'ConfigDumpInfo.xml'})
            require(actual==observed,'source output identity changed')
            proof=compare_source(expected,{name:data for name,data in tree.items() if name!='ConfigDumpInfo.xml'},self.witness['archive']['order'])
            cdi=OWN.dump_info(tree['ConfigDumpInfo.xml'],self.profile)
            check_identity_versions(self.witness['identities'],cdi,PHYS.configuration_versions(before))
            after=self.capture(label+'-after'); UPDATE.exact_snapshot(before,after)
            proof.update(cdi_identities_sha256=OWN.identity_digest(cdi[0]),cdi_versions_sha256=OWN.identity_digest(cdi[1]),
                         cdi_source_binding=True,full_sql_census_exact=True)
            require(PG.read_output(path,self.case_identity,set(tree))==(tree,observed),'source output changed after verification')
            # A successful process alone is not deletion custody. Bind only
            # the exact fully verified tree and its unchanged identity.
            bound=observed
            self.receipt[label+'_proof']=proof; self.record()
        except (Exception,KeyboardInterrupt) as error:
            self.receipt[label+'_verification_error']=str(error) or type(error).__name__; self.record()
            raise
        finally:
            try: self.clean_output(label+'-cleanup',path,bound)
            finally: self.check_new_stage_paths(label,baseline,path)

    def unchanged_command(self,label,before,*args,exit_code=0,diagnostic=None,stdout=''):
        proc=self.config(label,self.own_db,*args,accepted=None)
        UPDATE.exact_snapshot(before,self.capture(label+'-after'))
        allowed=(exit_code,0xffffffff) if exit_code==-1 else (exit_code,)
        message=proc.stderr.decode('utf-8').replace('\r\n','\n')
        output=proc.stdout.decode('utf-8').replace('\r\n','\n')
        require(proc.returncode in allowed and message==(diagnostic or '') and output==stdout,'wrong command exit or exact output envelope: '+label)
        if diagnostic is not None: self.receipt[label+'_diagnostic']=message
        self.receipt[label+'_full_sql_census_exact']=True; self.record()

    def empty_bundle_import(self,before):
        label='import-empty-noop'
        path=self.run/(label+'-input'); identity=None
        require(PHYS.absent(path),'owned empty bundle input already exists')
        baseline={entry.name for entry in self.run.iterdir()}
        try:
            proc=self.config(label+'-export',self.own_db,'config','export','all-extensions',path,accepted=None)
            require(proc.returncode==0 and not proc.stderr,'cannot export empty own extension bundle')
            children,identity=BUNDLE.validate_bundle(path,self.case_identity,{})
            require(not children,'empty bundle contains children')
            self.unchanged_command(label,before,'config','import','all-extensions',path,
                                   stdout=IMPORT_START+'[INFO] Импорт конфигурации из XML успешно завершен\n')
            require(BUNDLE.validate_bundle(path,self.case_identity,{})==(children,identity),'empty input bundle changed')
            self.receipt[label+'-proof']={'empty_stage':True,'full_sql_census_exact':True,'source_exact':True}
            self.record()
        finally:
            try: self.clean_output(label+'-cleanup',path,identity)
            finally: self.check_new_stage_paths(label,baseline,path)

    def run_case(self):
        require(HELPER.sha(self.args.binary)==self.args.binary_sha256,'sealed executable changed before case')
        verify_witness(self.witness)
        self.create(self.own_db)
        # The physical database is already explicitly allocated on F by the
        # custody helper. Never permit a default-volume CREATE fallback.
        self.config('create',self.own_db,'create','--locale=ru_RU')
        initial=self.capture('initial'); BUNDLE.initializer(initial)
        self.config('import-fixture',self.own_db,'config','import','--verify',self.witness['base']['path'])
        staged=self.capture('staged'); self.stage_change('fixture-stage-delta',initial,staged)
        self.apply('apply-fixture',staged)
        applied=self.capture('applied'); require(SQL.stage_empty(applied),'fixture stage retained')
        PHYS.settled_schema(applied)
        require(BUNDLE.table(applied,'config') and all(not BUNDLE.table(applied,t) for t in ('_extensionsinfo','_extensionsinfongs','configcas','configcassave','_extensionsrestruct','_extensionsrestructngs')),'fixture is not a nonempty main with no extensions')
        self.compare_export('export-fixture',applied)
        self.unchanged_command('separation-list',applied,'config','data-separation','list')
        self.unchanged_command('extension-list',applied,'config','extension','list')
        self.unchanged_command('extension-info-missing',applied,'config','extension','info','--name='+EXTENSION,exit_code=1,diagnostic=MISSING_INFO)
        self.bundle('bundle-absent',applied,mode='absent')
        self.bundle('bundle-existing',applied,mode='empty')
        self.empty_bundle_import(applied)
        self.bundle('bundle-occupied',applied,mode='occupied',refusal='[ERROR] output directory is not empty: {path}'+BUNDLE.SUFFIX)
        self.unchanged_command('extension-create-refused',applied,'config','extension','create','--name='+EXTENSION,exit_code=1,diagnostic=CREATE_REFUSAL)
        # A local disposable base has no cluster/infobase binding. This is
        # a measured missing-binding refusal, not a fabricated missing row.
        self.unchanged_command('extension-import-refused',applied,'config','import','--extension='+EXTENSION,self.witness['extension']['path'],exit_code=-1,diagnostic=IMPORT_REFUSAL,stdout=IMPORT_START)
        self.unchanged_command('extension-apply-refused',applied,'config','apply','--extension='+EXTENSION,'--dynamic=disable','--force',exit_code=-1,diagnostic=APPLY_REFUSAL,stdout=APPLY_START)
        self.apply('apply-repeat',applied); UPDATE.exact_snapshot(applied,self.capture('repeat-after'))
        verify_witness(self.witness)
        require(HELPER.sha(self.args.binary)==self.args.binary_sha256,'sealed executable changed during case')
        self.receipt.update(success=True,main_fixture_nonempty=True,data_separation_names=[],extension_names=[],
                            positive_bundles=2,children=0,refused_extension_writes=3,source_custody_exact=True)
        self.record()


def git_read(path,*args):
    env=dict(os.environ,GIT_OPTIONAL_LOCKS='0')
    return subprocess.check_output(['git','-C',str(path),*args],env=env,timeout=90).decode('utf-8').strip()


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary',type=Path,required=True); p.add_argument('--binary-sha256',required=True); p.add_argument('--commit',required=True)
    p.add_argument('--fixtures',type=Path,required=True); p.add_argument('--sqlcmd',type=Path,required=True)
    p.add_argument('--profile',choices=PROFILES,action='append')
    p.add_argument('--execute',action='store_true'); p.add_argument('--confirm-owned-targets',action='store_true'); args=p.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    require(re.fullmatch(r'[0-9a-f]{40}',args.commit) and re.fullmatch(r'[0-9a-f]{64}',args.binary_sha256),'complete sealed identity required')
    args.binary=args.binary.absolute(); args.sqlcmd=args.sqlcmd.absolute(); args.fixtures=args.fixtures.absolute()
    require(OWN.path_identity(args.binary)[0]==args.binary and args.binary.is_file() and HELPER.sha(args.binary)==args.binary_sha256,'sealed candidate differs')
    require(OWN.path_identity(args.sqlcmd)[0]==args.sqlcmd and args.sqlcmd.is_file() and args.sqlcmd.name.lower()=='sqlcmd.exe','unbound ordinary SQL administration executable')
    for name,digest_value in SQL.SQL_HELPERS.items(): require(HELPER.sha(LAB/name)==digest_value,'MSSQL custody helper differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}; env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    link=git_read(REPO,'ls-tree','HEAD','tests/fixtures/1c-fixtures').split()
    require(link[:3]==['160000','commit',PIN] and git_read(args.fixtures,'rev-parse','HEAD')==PIN and not git_read(args.fixtures,'status','--porcelain','--untracked-files=no'),'fixture pin or checkout differs')
    profiles=args.profile or list(PROFILES); require(len(set(profiles))==len(profiles),'duplicate profile')
    witnesses={profile:fixture_witness(args.fixtures,profile) for profile in profiles}
    aggregate_reserve()
    print(json.dumps({'profiles':profiles,'native_invocations':0,'fixture_pin':PIN,'reserve_bytes':RESERVE,'peak_bytes':PEAK,
        'expected':{profile:{'source_files':len(w['base']['files']),'source_bytes':sum(map(len,w['base']['files'].values())),
                              'identities':len(w['identities']),'extension_source_files':len(w['extension']['files']),'separators':w['separator_names']}
                    for profile,w in witnesses.items()}},ensure_ascii=False),flush=True)
    if not args.execute: return 0
    require(args.confirm_owned_targets,'explicit disposable confirmation required')
    root=LAB/('own-task7-fixture-mssql-'+uuid.uuid4().hex); require(PHYS.absent(root),'run already exists'); root.mkdir(); root_identity=OWN.path_identity(root)
    require(root_identity[0].parent==OWN.path_identity(LAB)[0],'run escaped lab')
    manifest={'build_info':build,'binary_sha256':args.binary_sha256,'runner_sha256':HELPER.sha(Path(__file__)),
              'native_invocations':0,'fixture_pin':PIN,'comparison_mode':'own_populated_main_fixture','complete':False,'cases':[]}
    def save():
        require(OWN.path_identity(root)==root_identity,'run identity changed'); SQL.save(root/'manifest.json',manifest)
    save(); print(root,flush=True)
    for profile in profiles:
        entry={'backend':'mssql','profile':profile,'success':False,'free_before_case':shutil.disk_usage(LAB).free}
        manifest['cases'].append(entry); save(); case=None; cleanup_ok=False
        try:
            aggregate_reserve(); case_args=copy.copy(args); case_args.profile=profile; case_args.empty_only=True
            case=Case(case_args,root,root_identity,witnesses[profile]); entry.update(owned_targets=case.receipt['owned_targets'],case_path=str(case.run)); save()
            case.prepare(); case.run_case()
        except (Exception,KeyboardInterrupt) as error:
            entry['error']=str(error) or type(error).__name__
            if case is not None:
                case.receipt.update(success=False,error=entry['error'])
                if case.prepared: case.record()
        finally:
            try:
                if case is None: entry['cleanup']={'status':'no resources created'}; cleanup_ok=True
                elif not case.prepared:
                    def persist(receipt): entry['cleanup']=receipt; save()
                    cleanup_ok=case.cleanup_partial(persist)
                else:
                    case.cleanup(); entry.update(success=case.receipt.get('success',False),cleanup=case.receipt['cleanup'],receipt_sha256=HELPER.sha(case.run/'manifest.json'))
                    cleanup_ok=OWN.cleanup_complete(case.receipt)
                verify_witness(witnesses[profile])
            except Exception as error: entry.update(success=False,cleanup_error=str(error))
            entry['free_after_case']=shutil.disk_usage(LAB).free; save()
        if not (entry['success'] and cleanup_ok): break
    manifest['complete']=len(manifest['cases'])==len(profiles) and all(entry['success'] for entry in manifest['cases']) and cleanup_ok
    save(); print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if manifest['complete'] else 1


if __name__=='__main__': raise SystemExit(main())
