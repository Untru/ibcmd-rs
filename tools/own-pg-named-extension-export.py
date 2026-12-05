"""Own-only PostgreSQL named extension export from frozen synthetic graphs (#817).

No independent native *XML* output exists for these exact identities. The
verbatim frozen manifest/descriptor graph independently specifies a bounded
three-file source tree. This checks semantic identity and complete membership,
not native XML byte parity. Dry run reads only the sealed binary/witnesses.
"""
import argparse
import base64
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'extension_update', Path(__file__).with_name('own-extension-update-pg.py'))
UPDATE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(UPDATE)
PHYS, SQL, OWN, LAB, HELPER = UPDATE.PHYS, UPDATE.SQL, UPDATE.OWN, UPDATE.LAB, UPDATE.HELPER
require = UPDATE.require
MD = '{http://v8.1c.ru/8.3/MDClasses}'
XR_URI = 'http://v8.1c.ru/8.3/xcf/readable'
XR = '{'+XR_URI+'}'
XSI = '{http://www.w3.org/2001/XMLSchema-instance}'
DI = '{http://v8.1c.ru/8.3/xcf/dumpinfo}'
PURPOSE = {'0':'Patch','1':'Customization','2':'AddOn'}
PROFILE_XML = {'8.3.27.2214':('2.20','Version8_3_27',61,25),
               '8.5.1.1529':('2.21','Version8_5_1',77,26)}
ROLE_COLLECTION = '09736b02-9cac-4e3f-b4f7-d3e9576ab948'
ROOT_CLASSES = ('9cd510cd-abfc-11d4-9434-004095e12fc7','9fcd25a0-4822-11d4-9414-008048da11f9',
                'e3687481-0a87-462c-a166-9f34594f9bba','9de14907-ec23-4a07-96f0-85521cb6b53b',
                '51f2d5d8-ea4d-4064-8892-82951750031e','e68182ea-4237-4383-967f-90c1e3370bc7',
                'fb282519-d103-4dd3-bc12-cb271d631dfc')
# Exact public diagnostics: dropin::run_export wraps ordinary errors but
# MissingExtension and OutputDirectoryNotEmpty use their own published text.
FAILED_SUFFIX='\n[ERROR] Экспорт конфигурации в XML завершен с ошибкой'
DISTRIBUTED='[ERROR] extension inventory: unclassified nonlocal selected extension'+FAILED_SUFFIX
ABSENT_NAME='[ERROR] Операция невозможна: расширение Absent не найдено'
MISSING_CAS='[ERROR] active extension CAS row is missing'+FAILED_SUFFIX
OCCUPIED='[ERROR] Операция невозможна, при выполнении экспорта конфигурации в XML обнаружены ошибки: Каталог {} не пуст.'


def a(value): return ('atom',str(value))


def identity(value):
    raw=UPDATE.atom(value)
    try: parsed=uuid.UUID(raw)
    except (ValueError,TypeError) as error: raise RuntimeError('unbound descriptor identity') from error
    require(parsed.int and str(parsed)==raw,'unbound descriptor identity')
    return raw


def contained_ids(tree):
    # The frozen header/form sections store an identity triple. The first
    # section has one extra empty 1,0,0 reference; do not confuse it with the
    # contained object's (nonzero UUID) identity.
    if isinstance(tree,list):
        if len(tree)==3 and tree[:2]==[a(1),a(0)] and tree[2]!=a(0):
            yield identity(tree[2])
        for child in tree: yield from contained_ids(child)


def expectations(tables,profile):
    """Decode only the independently classified exact witness shape.

    No expected XML, inferred UUID from candidate output, or re-encoded graph.
    The frozen cohort and slots are described in
    native-extension-create-descriptors-20261203.md (V68/V76 actual tuples).
    """
    UPDATE.validate_graph(tables,profile)
    version,compat,tuple_length,collection_count=PROFILE_XML[profile]
    cas={r['filename']:UPDATE.bytea(r['binarydata']) for r in tables['configcas']}
    registry=UPDATE.registry_rows(tables['_extensionsinfo'])
    result={}
    for index,name in enumerate(UPDATE.NAMES):
        active=UPDATE.decode_envelope(UPDATE.bytea(registry[name]['_extensionzippedinfo']))['root']
        uid,hashes=UPDATE.manifest_children(cas[active],profile)
        plain=PHYS.inflate_complete(cas[active]).decode('utf-8-sig').strip()
        mapping=HELPER.brace_tree(('{'+plain+'}').encode())[2]
        by_id={logical:base64.b64decode(UPDATE.atom(digest),validate=True).hex()
               for logical,digest in zip(mapping[1::2],mapping[2::2],strict=True)}
        require(uid in by_id and set(by_id.values())==hashes,'missing root descriptor mapping')
        [role_id]=set(by_id)-{uid}
        root=HELPER.brace_tree(PHYS.inflate_complete(cas[by_id[uid]]))
        role=HELPER.brace_tree(PHYS.inflate_complete(cas[by_id[role_id]]))
        role_name='ОсновнаяРоль'
        require(role==[a(1),[a(6),[a(3),[a(1),a(0),a(role_id)],role_name,[a(0)],'',a(0),a(0),
                      a('00000000-0000-0000-0000-000000000000'),a(0)],a(0),a(0),a(0)],a(0)],
                'not the frozen own role descriptor')
        require(len(root)==11 and root[:3]==[a(2),[a(uid)],a(7)]
                and tuple(UPDATE.atom(section[0]) for section in root[3:10])==ROOT_CLASSES,
                'not the frozen root descriptor shape')
        first=root[3][1]
        require(first[0]==a(1) and len(first)==3+collection_count
                and first[2]==a(collection_count),'root collection census differs')
        collections=first[3:]
        require([c for c in collections if c[1]!=a(0)]==[[a(ROLE_COLLECTION),a(1),a(role_id)]]
                and all(len(c)==2 for c in collections if c[1]==a(0)),
                'unexpected or incomplete source hierarchy')
        fields=first[1]
        require(len(fields)==tuple_length and fields[0]==a(68 if version=='2.20' else 76),
                'unclassified root dialect')
        header=fields[1]
        # DefaultRoles is the sole controlled root property; no other object
        # collections, language file or application module has a logical row.
        require(header==[a(0),[a(3),[a(1),a(0),header[1][1][2]],name,[a(0)],'',a(1),a(1),
                        a('6a447e3f-d9d7-4c97-a239-87e3fe6d8055'),a(3),
                        a('00000000-0000-0000-0000-000000000000'),a(0)]],
                'root name or controlled property differs')
        require(fields[39]==[a(0),a(1),['#',a('157fa490-4ce9-11d4-9415-008048da11f9'),[a(1),a(role_id)]]]
                and fields[3]==a(1) and fields[42]=='' and fields[43]==a(UPDATE.FORMATS[profile])
                and fields[44]==a(UPDATE.PURPOSES[index]) and fields[49]==a(1)
                and fields[14]==fields[15]=='', 'root default role/purpose/defaults differ')
        localized=(*range(4,9),64,65) if version=='2.21' else range(4,9)
        require(all(fields[slot]==[a(0)] for slot in localized),'root localized defaults differ')
        contained=[]
        for section in root[3:10]:
            ids=list(contained_ids(section))
            require(len(ids)==1,'unbound contained object ID')
            contained.append((UPDATE.atom(section[0]),ids[0]))
        require(len(set(v for _,v in contained))==7,'duplicate contained object ID')
        result[name]=dict(version=version,name=name,role=role_name,root_uuid=uid,role_uuid=role_id,
                          root_sha1=by_id[uid],role_sha1=by_id[role_id],purpose=PURPOSE[UPDATE.atom(fields[44])],
                          compatibility=compat,contained=contained)
    return result


def xml_document(data):
    """Return parsed tree and actual in-scope QName namespaces per element."""
    require(b'<!DOCTYPE' not in data.upper() and b'<!ENTITY' not in data.upper(),'DTD/entity not admitted')
    stack=[]; pending={}; scopes={}
    try:
        parser=ET.iterparse(io.BytesIO(data),events=('start','end','start-ns'))
        for event,value in parser:
            if event=='start-ns': pending[value[0]]=value[1]
            elif event=='start':
                scope={**(stack[-1] if stack else {}),**pending}
                scopes[value]=scope; stack.append(scope); pending={}
            else: stack.pop()
        return parser.root,scopes
    except ET.ParseError as error: raise RuntimeError('invalid source XML') from error


def one(node,tag):
    children=node.findall(tag)
    require(len(children)==1,'missing/duplicate XML member '+tag)
    return children[0]


def scalar(node,tag,value):
    child=one(node,tag)
    require(not child.attrib and len(child)==0 and (child.text or '')==value,'wrong scalar property '+tag)


def metadata(tree,path,kind,uid,version):
    root,scopes=xml_document(tree[path]); node=one(root,MD+kind)
    require(root.tag==MD+'MetaDataObject' and root.attrib=={'version':version}
            and len(root)==1 and node.attrib=={'uuid':uid},'metadata identity/dialect differs')
    return node,scopes


def source_members(expected):
    return {'Configuration.xml','Roles/'+expected['role']+'.xml','ConfigDumpInfo.xml'}


def validate_source(tree,expected):
    """Exact known XML membership, values, namespace and native CAS bindings."""
    require(set(tree)==source_members(expected),'wrong named source membership')
    e=expected; name=e['name']; role_name=e['role']; version=e['version']
    root,scopes=metadata(tree,'Configuration.xml','Configuration',e['root_uuid'],version)
    require([v.tag for v in root]==[MD+'InternalInfo',MD+'Properties',MD+'ChildObjects'],
            'unexpected Configuration blocks')
    internal=one(root,MD+'InternalInfo')
    contained=[]
    for item in internal:
        require(item.tag==XR+'ContainedObject' and [v.tag for v in item]==[XR+'ClassId',XR+'ObjectId'],
                'unknown root internal record')
        contained.append((one(item,XR+'ClassId').text,one(item,XR+'ObjectId').text))
    require(contained==e['contained'],'root contained identities differ')
    props=one(root,MD+'Properties')
    values={'ObjectBelonging':'Adopted','Name':name,'Synonym':'','Comment':'',
            'ConfigurationExtensionPurpose':e['purpose'],'KeepMappingToExtendedConfigurationObjectsByIDs':'true',
            'NamePrefix':'','ConfigurationExtensionCompatibilityMode':e['compatibility'],
            'ScriptVariant':'Russian','Vendor':'','Version':'','BriefInformation':'','DetailedInformation':'',
            'Copyright':'','VendorInformationAddress':'','ConfigurationInformationAddress':''}
    if version=='2.21': values.update(Caption='',ShortCaption='')
    require(len(props)==len(values)+1 and {v.tag for v in props}=={MD+k for k in (*values,'DefaultRoles')},
            'unexpected configuration properties')
    for prop,value in values.items(): scalar(props,MD+prop,value)
    default=one(props,MD+'DefaultRoles'); item=one(default,XR+'Item')
    ref_type=item.attrib.get(XSI+'type','')
    prefix,separator,local=ref_type.partition(':')
    require(len(default)==1 and len(item)==0 and set(item.attrib)=={XSI+'type'}
            and separator and local=='MDObjectRef' and scopes[item].get(prefix)==XR_URI
            and item.text=='Role.'+role_name,'wrong typed default role reference')
    children=one(root,MD+'ChildObjects')
    require(len(children)==1,'wrong ChildObjects membership'); scalar(children,MD+'Role',role_name)
    role,_=metadata(tree,'Roles/'+role_name+'.xml','Role',e['role_uuid'],version)
    require(len(role)==1,'unexpected role blocks')
    role_props=one(role,MD+'Properties')
    require(len(role_props)==3 and {v.tag for v in role_props}=={MD+'Name',MD+'Synonym',MD+'Comment'},
            'not a simple own role source')
    for p,v in (('Name',role_name),('Synonym',''),('Comment','')): scalar(role_props,MD+p,v)
    info,_=xml_document(tree['ConfigDumpInfo.xml'])
    require(info.tag==DI+'ConfigDumpInfo' and info.attrib=={'format':'Hierarchical','version':version}
            and len(info)==1,'wrong ConfigDumpInfo dialect')
    versions=one(info,DI+'ConfigVersions')
    require(all(v.tag==DI+'Metadata' and len(v)==0 and set(v.attrib)=={'name','id','configVersion'} for v in versions),
            'unexpected ConfigDumpInfo row shape')
    actual={v.attrib['name']:(v.attrib['id'],v.attrib['configVersion']) for v in versions}
    require(len(versions)==2 and actual=={'Configuration.'+name:(e['root_uuid'],e['root_sha1']),
                 'Role.'+role_name:(e['role_uuid'],e['role_sha1'])},'ConfigDumpInfo CAS identity census differs')
    return {'file_count':len(tree),'bytes':sum(map(len,tree.values())),
            'sha256':{path:UPDATE.digest(data) for path,data in sorted(tree.items())},'expected':e,
            'independent_graph_semantics':True,'native_xml_byte_parity_claimed':False}


def read_output(path,parent_identity,expected_paths):
    """Inspect only the exact, link-free owned tree; never read surprise files."""
    require(OWN.path_identity(path.parent)==parent_identity,'owned output parent changed')
    root_identity=OWN.path_identity(path)
    require(path.is_dir() and root_identity[0].parent==parent_identity[0],'output is not an owned directory')
    expected_dirs={str(Path(p).parent.as_posix()) for p in expected_paths}-{'.'}
    require(all('/' not in p for p in expected_dirs),'unsupported output nesting')
    actual={}; directories=set()
    pending=[path]
    while pending:
        directory=pending.pop()
        for child in directory.iterdir():
            resolved=OWN.path_identity(child)
            require(resolved[0].is_relative_to(root_identity[0]),'output descendant escaped')
            relative=child.relative_to(path).as_posix()
            if child.is_dir():
                require(relative in expected_dirs,'unexpected output directory '+relative)
                directories.add(relative); pending.append(child)
            else:
                require(child.is_file() and relative in expected_paths,'unexpected output file '+relative)
                actual[relative]=child.read_bytes()
    require(set(actual)==expected_paths and directories==expected_dirs,'output directory census differs')
    require(OWN.path_identity(path)==root_identity,'output identity changed while reading')
    return actual


def refusal(result,diagnostic):
    # Windows presents the platform's signed -1 exit as unsigned DWORD.
    exits=(1,) if diagnostic==ABSENT_NAME else (-1,0xffffffff)
    require(result.returncode in exits,'refused named export returned unexpected exit code')
    try: message=result.stderr.decode('utf-8').replace('\r\n','\n').rstrip('\n')
    except UnicodeDecodeError as error: raise RuntimeError('invalid export refusal diagnostic') from error
    require(message==diagnostic,'wrong named export refusal diagnostic')
    return message


def is_owned_stage(name):
    # Production prepare_atomic_staging_root creates exactly this fresh v4
    # direct child of the unique output parent. The pre-command name census
    # is mandatory in addition to this grammar, not a prefix-based sweep.
    return bool(re.fullmatch(r'\.ibcmd-rs-extension-export-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}',name))


def ordinary_file(path):
    info=path.lstat()
    return stat.S_ISREG(info.st_mode) and not (getattr(info,'st_file_attributes',0)&getattr(stat,'FILE_ATTRIBUTE_REPARSE_POINT',0))


class Case(UPDATE.Case):
    def __init__(self,args,root,root_identity,profile,witness,peak):
        super().__init__(args,root,root_identity,profile,witness,peak)
        self.receipt['scope']='own-pg-named-extension-export'
        self.expected=expectations(witness['tables'],profile)

    def clean_output(self,label,path):
        try:
            self.clean_owned(label,path,source=True)
            require(PHYS.absent(path),'named export cleanup did not remove output')
        except (Exception,KeyboardInterrupt) as error:
            entry=self.receipt.setdefault('cycle_cleanup',{}).setdefault(label,{'path':str(path)})
            entry.update(status='blocked',error=str(error))
            if not entry.get('evidence_hashes'):
                entry['evidence_status']='inventory/hash unavailable; exact path retained'
            self.receipt['success']=False
            self.record()
            raise

    def export_cycle(self,label,current,name,*,expected=None,mode='absent',diagnostic=None):
        require(re.fullmatch(r'[a-z0-9-]+',label) and mode in ('absent','empty','occupied'),
                'unbound export cycle')
        require((expected is None)!=(diagnostic is None),'provide exact positive or refusal')
        self.require_case_identity()
        path=self.run/(label+'-export')
        cleanup_label=label+'-output-cleanup'
        if not PHYS.absent(path):
            self.receipt.setdefault('cycle_cleanup',{})[cleanup_label]={
                'path':str(path),'status':'blocked','error':'output existed before cycle; retained'}
            self.record()
            raise RuntimeError('owned export output already exists')
        # Directory identities are checked before/after the command. Do not
        # recursively remove an unknown staging directory: it indicates a
        # product cleanup defect and needs a separately bound cleanup review.
        baseline_entries={entry.name for entry in self.run.iterdir()}
        initial=None; sentinel={}
        self.receipt[label+'-owned-output']={'path':str(path),'initial_mode':mode,
                                            'free_before':shutil.disk_usage(LAB).free}
        self.record()
        try:
            if mode!='absent':
                path.mkdir(); initial=OWN.path_identity(path)
                if mode=='occupied':
                    sentinel={'occupied.txt':b'existing own sentinel; must not be overwritten\n'}
                    (path/'occupied.txt').write_bytes(sentinel['occupied.txt'])
            # config itself checks exact target custody with this label.
            result=self.config(label,self.own_db,'config','export','--extension='+name,path,accepted=None)
            exact=current
            after=self.capture(label+'-after')
            UPDATE.exact_snapshot(exact,after)
            if expected is not None:
                require(result.returncode==0 and not result.stderr,'named export failed; inspect receipt')
                proof=validate_source(read_output(path,self.case_identity,source_members(expected)),expected)
            else:
                proof={'diagnostic':refusal(result,diagnostic),'no_publication':True}
                if initial is None:
                    require(PHYS.absent(path),'refused export published an absent output')
                else:
                    require(OWN.path_identity(path)==initial and read_output(path,self.case_identity,set(sentinel))==sentinel,
                            'refused export modified existing destination')
            proof.update(full_sql_census_exact=True,mode=mode,name=name)
            self.receipt[label+'-proof']=proof
            self.record()
        finally:
            try:
                self.clean_output(cleanup_label,path)
            finally:
                # Do not follow links or retry blocked deletions via parents.
                # The exact one fresh production stage may be owned only if
                # absent in the before-invocation census, with a valid v4
                # name, strict path/identity and no live process.
                self.require_case_identity()
                leftover={entry.name for entry in self.run.iterdir()
                          if not ordinary_file(entry) or is_owned_stage(entry.name)}-baseline_entries-{path.name}
                leftover.discard('candidate-data') # shared case cache; inherited cleanup owns it
                if leftover:
                    self.receipt['success']=False
                    known={member for member in leftover if is_owned_stage(member)}
                    if len(known)==1:
                        member=next(iter(known))
                        self.clean_output(label+'-unexpected-stage-cleanup',self.run/member)
                        leftover.remove(member)
                    for member in sorted(leftover):
                        target=self.run/member
                        self.receipt.setdefault('cycle_cleanup',{})[label+'-unclassified-'+member]={
                            'path':str(target),'status':'blocked','error':'unexpected exporter staging; not yet bound'}
                    self.record()
                    raise RuntimeError('exporter did not clean its staging directory')

    def corrupt_control(self,current):
        row=UPDATE.registry_rows(current['tables']['_extensionsinfo'])[UPDATE.SELECTED]
        root=UPDATE.decode_envelope(UPDATE.bytea(row['_extensionzippedinfo']))['root']
        rows=[entry for entry in current['tables']['configcas'] if entry['filename']==root]
        require(re.fullmatch(r'[0-9a-f]{40}',root) and len(rows)==1 and rows[0]['partno']==0,
                'unbound missing-CAS source row')
        self.custody('missing-control-custody',self.own_db)
        count=self.pg('missing-control-remove',self.own_db.name,
            f"WITH removed AS (DELETE FROM ONLY public.configcas WHERE filename='{root}' AND partno=0 RETURNING 1) SELECT count(*) FROM removed;")
        require(count=='1','missing-CAS control row census differs')
        try:
            missing=self.capture('missing-control-before')
            UPDATE.require_missing_control(current,missing,root)
            self.export_cycle('refuse-missing-cas',missing,UPDATE.SELECTED,diagnostic=MISSING_CAS)
        finally:
            self.custody('missing-control-restore-custody',self.own_db)
            self.pg('missing-control-insert',self.own_db.name,
                    UPDATE.insert_transaction(UPDATE.insert_rows_sql('configcas',rows)),hash_only=True)
            UPDATE.exact_snapshot(current,self.capture('missing-control-restored'))
        self.receipt['missing_control_exact_restored']=True
        self.record()

    def run_case(self):
        require(self.profile in UPDATE.PROFILES and self.backend=='postgres','unbound export target')
        self.create(self.own_db)
        self.config('create',self.own_db,'create','--create-database','--locale=ru_RU')
        current=self.seed(self.capture('initial'))
        selected=UPDATE.registry_rows(current['tables']['_extensionsinfo'])[UPDATE.SELECTED]
        require(selected['_usedindistributedinfobase'] is True and
                UPDATE.decode_envelope(UPDATE.bytea(selected['_extensionzippedinfo']))['active'] is False,
                'original frozen flags differ')
        self.export_cycle('refuse-distributed',current,UPDATE.SELECTED,diagnostic=DISTRIBUTED)
        # An unrelated distributed row must not contaminate selection of an
        # otherwise valid local named graph. Exercise these peers *before*
        # making the patch row local.
        for index,name in enumerate(UPDATE.NAMES[1:],1):
            self.export_cycle('export-'+str(index),current,name,expected=self.expected[name],
                              mode='empty' if index==1 else 'absent')
        # Existing production update route: no direct flag, epoch, or CAS
        # edits. Full independent before/after transition and graph proof.
        current=self.update('clear-distributed','used-in-distributed-infobase',False,current)
        selected=UPDATE.registry_rows(current['tables']['_extensionsinfo'])[UPDATE.SELECTED]
        require(selected['_usedindistributedinfobase'] is False and
                UPDATE.decode_envelope(UPDATE.bytea(selected['_extensionzippedinfo']))['active'] is False,
                'localization changed the inactive flag')
        self.export_cycle('export-0',current,UPDATE.SELECTED,expected=self.expected[UPDATE.SELECTED])
        self.export_cycle('refuse-absent-name',current,'Absent',diagnostic=ABSENT_NAME)
        self.export_cycle('refuse-occupied',current,UPDATE.NAMES[1],mode='occupied',
                          diagnostic=OCCUPIED.format(self.run/'refuse-occupied-export'))
        self.corrupt_control(current)
        self.receipt.update(success=True,positive_exports=3,refusals=4,native_invocations=0,
                            frozen_descriptor_graph_oracle=True,native_xml_byte_parity_claimed=False)
        self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',required=True,type=Path)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    parser.add_argument('--profile',action='append',choices=UPDATE.PROFILES)
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    args=parser.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    require(re.fullmatch(r'[0-9a-f]{40}',args.commit) and re.fullmatch(r'[0-9a-fA-F]{64}',args.binary_sha256),
            'complete commit and binary digests required')
    args.sqlcmd=None
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed candidate differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    profiles=args.profile or UPDATE.PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    witnesses={profile:UPDATE.read_oracle(profile) for profile in profiles}
    expected={p:expectations(witnesses[p]['tables'],p) for p in profiles}
    peak=3*SQL.GIB
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+peak
    print(json.dumps({'profiles':list(profiles),'native_invocations':0,'eligible':eligible,
                      'witnesses':{p:w['proof'] for p,w in witnesses.items()},'expected':expected}),flush=True)
    if not args.execute: return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-pg-named-extension-export-'+uuid.uuid4().hex)
    root.mkdir(); identity=OWN.path_identity(root)
    require(identity[0].parent==OWN.path_identity(LAB)[0],'run escaped lab root')
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),
              'update_runner_sha256':HELPER.sha(Path(UPDATE.__file__)),'custody_runner_sha256':HELPER.sha(Path(PHYS.__file__)),
              'native_invocations':0,'complete':False,'reserve_bytes':SQL.RESERVE,'peak_bytes':peak,'cases':[]}
    print(root,flush=True)
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        entry={'backend':'postgres','profile':profile,'success':False,'free_before_case':shutil.disk_usage(LAB).free}
        manifest['cases'].append(entry); SQL.save(root/'manifest.json',manifest)
        case=None; cleanup_ok=False; interrupted=False
        try:
            require(entry['free_before_case']>=SQL.RESERVE+peak,'next case exceeds reserve')
            case=Case(args,root,identity,profile,witnesses[profile],peak)
            entry.update(owned_targets=case.receipt['owned_targets'],case_path=str(case.run))
            SQL.save(root/'manifest.json',manifest)
            case.prepare(); case.run_case()
        except (Exception,KeyboardInterrupt) as error:
            interrupted=isinstance(error,KeyboardInterrupt)
            entry['error']=str(error) or type(error).__name__
            if case is not None:
                case.receipt.update(success=False,error=entry['error'])
                if case.prepared: case.record()
        finally:
            try:
                if case is None:
                    entry['cleanup']={'status':'no resources created'}; cleanup_ok=True
                elif not case.prepared:
                    def persist_partial(receipt):
                        entry['cleanup']=receipt; SQL.save(root/'manifest.json',manifest)
                    cleanup_ok=case.cleanup_partial(persist_partial)
                else:
                    case.cleanup()
                    require(UPDATE.read_oracle(profile)['proof']==witnesses[profile]['proof'],'frozen witness changed during replay')
                    entry.update(success=case.receipt.get('success',False),cleanup=case.receipt['cleanup'],
                                 receipt_sha256=HELPER.sha(case.run/'manifest.json'))
                    cleanup_ok=OWN.cleanup_complete(case.receipt)
            except Exception as error:
                entry.update(success=False,cleanup_error=str(error))
            entry['free_after_case']=shutil.disk_usage(LAB).free
            SQL.save(root/'manifest.json',manifest)
        if interrupted or not cleanup_ok or not entry['success']:
            print('case stopped; no retry',root/'manifest.json',flush=True)
            return 1
    manifest['complete']=True; SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0


if __name__=='__main__': raise SystemExit(main())
