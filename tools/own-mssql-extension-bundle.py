"""Own-only local MSSQL extension bundle replay (#817), dry-run by default.

Consumes only an explicitly sealed *successful* PG synthetic post-update
graph. No native signature, license, authentication or tenant modifications.
SQL Server allocates its own rowversion; this is not native raw parity.
"""
import argparse
import base64
import datetime as dt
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

sys.dont_write_bytecode=True
SPEC=importlib.util.spec_from_file_location('named_pg',Path(__file__).with_name('own-pg-named-extension-export.py'))
PG=importlib.util.module_from_spec(SPEC); SPEC.loader.exec_module(PG)
UPDATE,PHYS,SQL,OWN,LAB,HELPER=PG.UPDATE,PG.PHYS,PG.SQL,PG.OWN,PG.LAB,PG.HELPER
require=UPDATE.require
TRANSFER_MODE='synthetic_pg_to_mssql_read_only_projection'
EMPTY_MODE='own_empty_mssql_extension_inventory'
TRANSFER_FIELDS={'profile','build_info','binary_sha256','witness_proof','seed_proof','update_proof',
    'post_update_snapshot_sha256','post_update_scope_catalog_sha256','graph_proof','restored_exact',
    'comparison_mode','native_raw_or_rowversion_parity_claimed','tables'}
SUFFIX='\n[ERROR] Экспорт всех расширений конфигурации в XML завершен с ошибкой'
MISMATCH='[ERROR] transaction rolled back before COMMIT: requested source dialect does not match the admitted extension CAS storage profile'
REG_LAYOUT=(('_IDRRef','binary',16,0,0),('_ExtensionOrder','numeric',5,9,0),('_ExtName','nvarchar',510,0,0),
            ('_UpdateTime','datetime2',6,19,0),('_ExtensionUsePurpose','numeric',5,2,0),('_ExtensionScope','numeric',5,2,0),
            ('_ExtensionZippedInfo','varbinary',-1,0,0),('_MasterNode','nvarchar',-1,0,0),
            ('_UsedInDistributedInfoBase','binary',1,0,0),('_Version','timestamp',8,0,0))
CAS_LAYOUT=(('FileName','nvarchar',256,0,0),('Creation','datetime2',6,19,0),('Modified','datetime2',6,19,0),
            ('Attributes','smallint',2,5,0),('DataSize','bigint',8,19,0),('BinaryData','varbinary',-1,0,0),('PartNo','int',4,10,0))


def validate_transfer(data,frozen,profile,commit,binary_sha):
    require(isinstance(data,dict) and set(data)==TRANSFER_FIELDS,'unbound transfer fields')
    build=data['build_info']
    require(data['profile']==profile and isinstance(build,dict) and build.get('package')=='ibcmd-rs'
            and build.get('commit')==commit and build.get('dirty') is False
            and data['binary_sha256']==binary_sha,'transfer sealed build differs')
    require(data['comparison_mode']==TRANSFER_MODE and data['restored_exact'] is True
            and data['native_raw_or_rowversion_parity_claimed'] is False,'unbound successful own-only transfer')
    for name in ('post_update_snapshot_sha256','post_update_scope_catalog_sha256'):
        require(isinstance(data[name],str) and re.fullmatch(r'[0-9a-f]{64}',data[name]),'invalid transfer digest')
    original=frozen['tables']
    require(data['witness_proof']==frozen['proof'] and data['seed_proof']==UPDATE.validate_graph(original,profile),
            'transfer not bound to frozen graph and exact own seed')
    tables=data['tables']; require(isinstance(tables,dict) and set(tables)==set(UPDATE.SEED_TABLES),'unexpected transfer table census')
    after={**{name:[] for name in UPDATE.EMPTY_TABLES},**tables}
    require(data['graph_proof']==UPDATE.validate_graph(after,profile,initial=False),'transfer graph proof differs')
    old=UPDATE.registry_rows(original['_extensionsinfo']); actual=UPDATE.registry_rows(tables['_extensionsinfo'])
    # Verify the actual producer's ordinary own update, never produce a seed
    # blob from this expectation. CAS and every other registry row exact.
    wanted=UPDATE.project_row(old[UPDATE.SELECTED],'used-in-distributed-infobase',False)
    require(actual==dict(old,**{UPDATE.SELECTED:wanted}) and all(not row['_usedindistributedinfobase'] for row in actual.values()),
            'transfer is not exact localized PG postimage')
    require(sorted(map(SQL.canonical,tables['configcas']))==sorted(map(SQL.canonical,original['configcas'])),
            'transferred CAS bytes differ from frozen graph')
    expected_proof={'property':'used-in-distributed-infobase','version_before':old[UPDATE.SELECTED]['_version'],
                    'version_after':wanted['_version'],'inner_prior_exact':True,
                    'selected_sha256':UPDATE.digest(UPDATE.bytea(wanted['_extensionzippedinfo'])),'unrelated_exact':True}
    require(data['update_proof']==expected_proof,'unbound own update receipt')
    return {'tables':tables,'expected':PG.expectations(original,profile),'proof':data['graph_proof']}


def binary_json(value): return {'binary':base64.b64encode(value).decode('ascii')}


def binary(value):
    require(isinstance(value,dict) and set(value)=={'binary'},'unexpected MSSQL binary wrapper')
    return base64.b64decode(value['binary'],validate=True)


def integer(value):
    if type(value) is int: return value
    require(isinstance(value,dict) and set(value)=={'$exact_decimal'}
            and isinstance(value['$exact_decimal'],str) and re.fullmatch(r'-?\d+(?:\.0+)?',value['$exact_decimal']),
            'unexpected MSSQL integer/decimal value')
    return int(value['$exact_decimal'].split('.')[0])


def date_value(value,offset):
    require(offset in (0,2000) and isinstance(value,str) and re.fullmatch(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}',value),
            'unexpected cross-backend date/offset')
    try:
        date=dt.datetime.fromisoformat(value)
        date=date.replace(year=date.year+offset)
    except ValueError as error: raise RuntimeError('unrepresentable SQL Server date') from error
    return {'datetime':date.isoformat(timespec='seconds')+'.0000000'}


def project_rows(tables,offset):
    """Expected physical MSSQL values, NOT the seed source or new epoch."""
    require(offset in (0,2000),'unclassified MSSQL YearOffset')
    projected={name:[] for name in UPDATE.SEED_TABLES}
    for src in tables['_extensionsinfo']:
        require(set(src)==UPDATE.REGISTRY_FIELDS and src['_usedindistributedinfobase'] is False,'unbound local seed row')
        row=dict(src); row.pop('_version') # SQL Server allocates it
        for key in ('_idrref','_extensionzippedinfo'): row[key]=binary_json(UPDATE.bytea(src[key]))
        row['_usedindistributedinfobase']=binary_json(b'\0')
        row['_updatetime']=date_value(src['_updatetime'],offset)
        projected['_extensionsinfo'].append(row)
    for src in tables['configcas']:
        require(set(src)==UPDATE.CAS_FIELDS,'unbound CAS seed row')
        row=dict(src); row['binarydata']=binary_json(UPDATE.bytea(src['binarydata']))
        for key in ('creation','modified'): row[key]=date_value(src[key],offset)
        projected['configcas'].append(row)
    return projected


def table(snapshot,name):
    matches=[rows for actual,rows in snapshot['tables'].items() if actual.lower()==name]
    require(len(matches)==1,'absent or ambiguous table '+name)
    result=[]
    for row in matches[0]:
        normalized={key.lower():value for key,value in row.items()}
        require(len(normalized)==len(row),'ambiguous SQL column names')
        result.append(normalized)
    return result


def verify_seed(before,after,projected):
    delta=SQL.differences(before,after)
    require(delta['catalog_equal'] and {name.lower() for name in delta['tables_changed']}==set(UPDATE.SEED_TABLES),
            'seed changed unrelated table/catalog')
    epochs={}; actual={}
    for name in UPDATE.SEED_TABLES:
        require(not table(before,name),'seed target not empty')
        rows=table(after,name)
        require(len(rows)==len(projected[name]),'seed row count differs')
        for row in rows:
            if name=='_extensionsinfo':
                epoch=binary(row.pop('_version',None))
                require(len(epoch)==8 and any(epoch) and row['_extname'] not in epochs and epoch.hex() not in epochs.values(),
                        'unexpected SQL Server generated rowversion')
                epochs[row['_extname']]=epoch.hex()
                integers=('_extensionorder','_extensionusepurpose','_extensionscope')
            else: integers=('partno','attributes','datasize')
            for key in integers: row[key]=integer(row.get(key))
        require(sorted(map(SQL.canonical,rows))==sorted(map(SQL.canonical,projected[name])),'MSSQL exact physical graph projection differs')
        actual[name]=UPDATE.digest(SQL.canonical(sorted(map(SQL.canonical,rows))).encode())
    return {'only_two_relations_changed':True,'server_allocated_rowversions':epochs,'projected_row_sha256':actual}


def initializer(snapshot):
    # Fresh empty main and registry, not a historical or populated template.
    for name in (set(UPDATE.EMPTY_TABLES)|set(UPDATE.SEED_TABLES))-{'_yearoffset'}:
        require(not table(snapshot,name),'unexpected initializer rows in '+name)
    require(len(table(snapshot,'_yearoffset'))==1 and set(table(snapshot,'_yearoffset')[0])=={'offset'},'unbound YearOffset row')
    offset=integer(table(snapshot,'_yearoffset')[0]['offset'])
    require(offset in (0,2000),'unclassified initializer offset')
    PHYS.settled_schema(snapshot); SQL.no_assigned_users(snapshot)
    for name,expected in (('_extensionsinfo',REG_LAYOUT),('configcas',CAS_LAYOUT)):
        columns=[row for row in snapshot['catalog']['columns'] if row['table'].lower()==name]
        require(tuple((r['column'],r['type'],r['max_length'],r['precision'],r['scale']) for r in columns)==expected
                and all(r['nullable'] is False for r in columns),'unbound MSSQL seed schema '+name)
    return offset


def read_transfer(path,sha,profile,commit,binary_sha):
    require(re.fullmatch(r'[0-9a-f]{64}',sha),'complete transferred graph SHA required')
    path=path.absolute()
    require(path.name=='cross-backend-graph.json' and path.is_relative_to(LAB),'unowned transfer path')
    parent=PHYS.contained_directory(path.parent,OWN.path_identity(LAB))
    identity=OWN.path_identity(path)
    require(identity[0].parent==parent[0] and path.is_file(),'unbound graph file')
    data=path.read_bytes()
    require(OWN.path_identity(path)==identity and OWN.path_identity(path.parent)==parent and UPDATE.digest(data)==sha,'transferred graph identity/hash changed')
    frozen=UPDATE.read_oracle(profile)
    result=validate_transfer(SQL.read_json(data.decode('utf-8')),frozen,profile,commit,binary_sha)
    result.update(data=data,identity=identity,parent=parent,sha=sha,frozen=frozen['proof'])
    return result


def require_same_transfer(original,reopened):
    require(all(original[key]==reopened[key] for key in ('identity','parent','sha','proof','frozen')),
            'transfer or frozen witness changed')


def validate_bundle(path,parent,expected):
    require(OWN.path_identity(path.parent)==parent,'bundle output parent changed')
    identity=OWN.path_identity(path)
    require(path.is_dir() and identity[0].parent==parent[0],'unbound bundle root')
    require({child.name for child in path.iterdir()}==set(expected),'wrong bundle child census')
    children={}; identities={}
    for name,proof in expected.items():
        tree,child_identity=PG.read_output(path/name,identity,PG.source_members(proof))
        children[name]=PG.validate_source(tree,proof); identities[name]=child_identity
    require(OWN.path_identity(path)==identity and {child.name for child in path.iterdir()}==set(expected)
            and all(OWN.path_identity(path/name)==saved for name,saved in identities.items()),'bundle tree identity changed')
    return children,identity


class Case(PG.Case):
    # Inherit the already reviewed exact output/stage cleanup (no stage
    # re-adoption), but use only the ordinary owned MSSQL custody transport.
    def __init__(self,args,root,root_identity,transfer,peak):
        PHYS.Case.__init__(self,args,root,root_identity,'mssql',args.profile,transfer['proof'],peak)
        self.transfer=transfer
        self.receipt.update(scope=EMPTY_MODE if args.empty_only else 'synthetic-mssql-extension-bundle',graph_transfer_sha256=transfer['sha'],
                            native_raw_or_rowversion_parity_claimed=False)

    def capture(self,label):
        require(re.fullmatch(r'[a-z0-9-]+',label),'unbound snapshot label')
        path=self.run/(label+'.snapshot.json')
        targets=(path,path.with_suffix('.tmp'),
                 self.own_db.directory/(label+'-rows.json'),self.own_db.directory/(label+'-catalog.json'))
        for index,target in enumerate(targets):
            if not PHYS.absent(target):
                self.receipt.setdefault('cycle_cleanup',{})[label+'-snapshot-'+str(index)]={
                    'path':str(target),'status':'blocked','error':'snapshot target existed before capture; retained'}
                self.record(); raise RuntimeError('snapshot target already exists')
        try:
            result=self.snapshot(label,self.own_db)
            SQL.no_assigned_users(result)
            # In addition to the pinned complete row/column/index snapshot,
            # bind actual ordinary relation IDs and policy/trigger census.
            facts=self.ms(label+'-relation-catalog',
                'SET NOCOUNT ON; '+f'USE [{self.own_db.name}]; '+
                "SELECT CONVERT(varchar(12),t.object_id)+'|'+s.name+'|'+t.name+'|'+CONVERT(varchar(2),t.temporal_type)+'|'+CONVERT(varchar(2),t.is_memory_optimized)+'|'+CONVERT(varchar(12),(SELECT COUNT(*) FROM sys.triggers g WHERE g.parent_id=t.object_id AND g.is_disabled=0)) FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id ORDER BY t.object_id; "+
                "SELECT CONVERT(varchar(12),p.target_object_id)+'|'+CONVERT(varchar(12),p.object_id)+'|'+CONVERT(varchar(2),s.is_enabled) FROM sys.security_predicates p JOIN sys.security_policies s ON s.object_id=p.object_id ORDER BY p.target_object_id,p.object_id;")
            require(isinstance(facts,str) and bool(facts.strip()),'missing MSSQL relation catalog')
            result['catalog']['scope']=facts
            self.receipt[label+'_scope_sha256']=UPDATE.digest(facts.encode()); self.record()
            return result
        finally:
            failures=[]
            for index,target in enumerate(targets):
                tag=label+'-snapshot-'+str(index)
                try:
                    if not PHYS.absent(target): self.clean_owned(tag,target,source=True)
                    require(PHYS.absent(target),'owned snapshot still exists')
                except (Exception,KeyboardInterrupt) as error:
                    entry=self.receipt.setdefault('cycle_cleanup',{}).setdefault(tag,{'path':str(target)})
                    entry.update(status='blocked',error=str(error) or type(error).__name__)
                    self.receipt['success']=False; self.record(); failures.append(str(target))
            require(not failures,'snapshot cleanup blocked: '+', '.join(failures))

    def prune_scratch(self,*,retain_database=False):
        # Unbound paths must not be resolved/re-adopted via a broad prune.
        # The PG harness guards the exact case children; MSSQL additionally
        # has an independently bound physical database directory.
        blocked={Path(v['path']).absolute():v for v in self.receipt.get('cycle_cleanup',{}).values() if v.get('status')=='blocked'}
        if not blocked: return PHYS.Case.prune_scratch(self,retain_database=retain_database)
        PG.Case.prune_scratch(self,retain_database=retain_database)
        db=self.own_db.directory
        if PHYS.absent(db): return
        receipt=self.receipt['cleanup']['scratch']
        require(OWN.path_identity(db)==self.db_identity and OWN.path_identity(db.parent)==self.db_parent_identity,
                'owned SQL directory identity changed before final cleanup')
        for index,target in enumerate(db.iterdir()):
            absolute=target.absolute()
            if any(absolute.is_relative_to(path) or path.is_relative_to(absolute) for path in blocked): continue
            if target.name in ('data.mdf','log.ldf') or (target.is_file() and target.suffix.lower() in ('.json','.bak')):
                self.clean_owned('final-sql-disjoint-'+str(index),target)
            else:
                receipt['retained'][str(target)]={'reason':'unclassified SQL scratch; retained'}
        if not any(db.iterdir()) and not any(path.is_relative_to(db.absolute()) for path in blocked):
            self.call('final-sql-directory-idle',[SQL.PS,'-NoProfile','-NonInteractive','-Command',
                      OWN.scratch_process_guard_script([self.db_identity[0]])],cleanup=True)
            require(OWN.path_identity(db)==self.db_identity and OWN.path_identity(db.parent)==self.db_parent_identity,'SQL directory replaced')
            db.rmdir(); require(PHYS.absent(db),'SQL directory not removed')
        receipt['free_after']=shutil.disk_usage(LAB).free; self.record()

    def seed(self,initial):
        offset=initializer(initial); projected=project_rows(self.transfer['tables'],offset)
        self.custody('graph-seed-custody',self.own_db)
        db_id,date=self.db_catalog_identity
        script=Path(__file__).with_name('own-mssql-extension-bundle-seed.ps1').resolve(strict=True)
        actual=self.call('graph-seed',[SQL.PS,'-NoProfile','-NonInteractive','-File',script,
            '-Database',self.own_db.name,'-ExpectedDbId',str(db_id),'-ExpectedDbDate',date,
            '-DataPath',self.db_identity[0]/'data.mdf','-LogPath',self.db_identity[0]/'log.ldf',
            '-Offset',str(offset),'-GraphSha',self.transfer['sha'],'-Profile',self.profile],
            stdin=base64.b64encode(self.transfer['data']),own=True,hash_only=True,accepted=None)
        # Preserve an actionable, non-content-bearing diagnostic from the
        # helper without persisting SQL parameters or the raw graph.
        if actual.returncode:
            location=re.search(rb':(\d+)\s+char:\d+',actual.stderr)
            self.receipt['seed_failure']={'exit':actual.returncode,
                'script_line':int(location.group(1)) if location else None}
            self.record()
            raise RuntimeError('graph seed helper refused; hashed diagnostic and source line retained')
        require(actual.stdout.decode('utf-8').strip()=='registry=3 cas=9 rowversion=server-owned' and not actual.stderr,'seed receipt differs')
        seeded=self.capture('seeded')
        self.receipt['seed_proof']=verify_seed(initial,seeded,projected); self.receipt['seed_offset']=offset; self.record()
        return seeded

    def bundle(self,label,before,*,mode='absent',requested=None,refusal=None):
        require(re.fullmatch(r'[a-z0-9-]+',label) and mode in ('absent','empty','occupied'),'unbound bundle cycle')
        self.require_case_identity(); path=self.run/(label+'-export'); cleanup_label=label+'-cleanup'
        if not PHYS.absent(path):
            self.block_output(cleanup_label,path,'output existed before cycle; retained'); raise RuntimeError('output already exists')
        baseline={entry.name for entry in self.run.iterdir()}; identity=None; sentinel={}
        self.receipt[label+'-output']={'path':str(path),'mode':mode,'free_before':shutil.disk_usage(LAB).free}; self.record()
        try:
            if mode!='absent':
                path.mkdir(); identity=OWN.path_identity(path)
                if mode=='occupied':
                    sentinel={'sentinel.txt':b'own destination sentinel; preserve exactly\n'}
                    (path/'sentinel.txt').write_bytes(sentinel['sentinel.txt'])
            self.custody(label+'-custody',self.own_db)
            profile=requested or self.profile
            # The ordinary candidate connection and explicit profile match
            # config(); the mismatch negative only changes the CLI flag.
            result=self.call(label,[self.args.binary,'infobase','config','export','all-extensions',path,
                *self.connection(self.own_db,True),'--data='+str(self.run/'candidate-data'),'--platform='+profile],own=True,accepted=None)
            UPDATE.exact_snapshot(before,self.capture(label+'-after'))
            if refusal is None:
                require(result.returncode==0 and not result.stderr,'bundle export failed')
                children,identity=validate_bundle(path,self.case_identity,self.transfer['expected'])
                self.receipt[label+'-proof']={'children':children,'full_sql_census_exact':True}
            else:
                diagnostic=refusal.format(path=path)
                actual=result.stderr.decode('utf-8').replace('\r\n','\n').rstrip('\n')
                require(result.returncode in (-1,0xffffffff) and actual==diagnostic,'unbound bundle refusal diagnostic')
                if identity is None: require(PHYS.absent(path),'refused bundle published destination')
                else:
                    tree,saved=PG.read_output(path,self.case_identity,set(sentinel))
                    require(saved==identity and tree==sentinel,'refused bundle changed occupied destination')
                self.receipt[label+'-proof']={'refused':True,'diagnostic':actual,'full_sql_census_exact':True}
            self.record()
        finally:
            try: self.clean_output(cleanup_label,path,identity)
            finally: self.check_new_stage_paths(label,baseline,path)

    def run_case(self):
        self.create(self.own_db)
        self.config('create',self.own_db,'create','--create-database','--locale=ru_RU')
        initial=self.capture('initial'); initializer(initial)
        result=self.config('data-separation-empty',self.own_db,'config','data-separation','list')
        require(result.returncode==0 and result.stdout==b'' and not result.stderr,'empty separator result differs')
        UPDATE.exact_snapshot(initial,self.capture('data-separation-empty-after'))
        self.receipt['data_separation_empty_exact']=True; self.record()
        if self.args.empty_only:
            require(not self.transfer['expected'] and self.transfer['sha'] is None,'empty-only mode has a graph')
            self.bundle('empty-bundle-absent',initial,mode='absent')
            self.bundle('empty-bundle-existing',initial,mode='empty')
            self.bundle('occupied',initial,mode='occupied',refusal='[ERROR] output directory is not empty: {path}'+SUFFIX)
            self.receipt.update(success=True,positive_bundles=2,children=0,refusals=1,native_invocations=0,
                                comparison_mode=EMPTY_MODE,native_raw_or_rowversion_parity_claimed=False); self.record()
            return
        seeded=self.seed(initial)
        self.bundle('bundle',seeded,mode='empty' if self.profile=='8.5.1.1529' else 'absent')
        self.bundle('occupied',seeded,mode='occupied',refusal='[ERROR] output directory is not empty: {path}'+SUFFIX)
        other=next(profile for profile in UPDATE.PROFILES if profile!=self.profile)
        # Source-only public refusal, no artificial graph mutation. Require
        # the dedicated MSSQL transaction owner's confirmed rollback context.
        refusal=MISMATCH+SUFFIX
        self.bundle('dialect-mismatch',seeded,requested=other,refusal=refusal)
        self.receipt.update(success=True,positive_bundles=1,children=3,refusals=2,native_invocations=0,
                            comparison_mode=TRANSFER_MODE,native_raw_or_rowversion_parity_claimed=False); self.record()


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary',type=Path,required=True); p.add_argument('--binary-sha256',required=True); p.add_argument('--commit',required=True)
    p.add_argument('--sqlcmd',type=Path,required=True); p.add_argument('--profile',choices=UPDATE.PROFILES,required=True)
    p.add_argument('--graph',type=Path); p.add_argument('--graph-sha256')
    p.add_argument('--empty-only',action='store_true',help='test only a genuinely empty own-created database, without synthetic graph seeding')
    p.add_argument('--execute',action='store_true'); p.add_argument('--confirm-owned-targets',action='store_true'); args=p.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    require(re.fullmatch(r'[0-9a-f]{40}',args.commit) and re.fullmatch(r'[0-9a-f]{64}',args.binary_sha256),'complete sealed build digests required')
    args.binary=args.binary.resolve(strict=True); args.sqlcmd=args.sqlcmd.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256 and args.sqlcmd.name.lower()=='sqlcmd.exe','sealed executable binding differs')
    for name,digest in SQL.SQL_HELPERS.items(): require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}; env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    if args.empty_only:
        require(args.graph is None and args.graph_sha256 is None,'empty-only mode does not consume a graph')
        transfer={'proof':{},'expected':{},'sha':None}; comparison_mode=EMPTY_MODE
    else:
        require(args.graph is not None and args.graph_sha256 is not None,'exact graph and SHA required')
        transfer=read_transfer(args.graph,args.graph_sha256,args.profile,args.commit,args.binary_sha256); comparison_mode=TRANSFER_MODE
    peak=3*SQL.GIB; eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+peak
    print(json.dumps({'profile':args.profile,'graph_sha256':transfer['sha'],'graph_proof':transfer['proof'],
                      'eligible':eligible,'native_invocations':0,'comparison_mode':comparison_mode}),flush=True)
    if not args.execute: return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-mssql-extension-bundle-'+uuid.uuid4().hex); root.mkdir(); root_identity=OWN.path_identity(root)
    require(root_identity[0].parent==OWN.path_identity(LAB)[0],'run escaped lab root')
    manifest={'build_info':build,'binary_sha256':args.binary_sha256,'runner_sha256':HELPER.sha(Path(__file__)),
        'seed_script_sha256':None if args.empty_only else HELPER.sha(Path(__file__).with_name('own-mssql-extension-bundle-seed.ps1')),'comparison_mode':comparison_mode,
        'transfer_sha256':transfer['sha'],'native_invocations':0,'complete':False,'cases':[]}
    entry={'backend':'mssql','profile':args.profile,'success':False,'free_before_case':shutil.disk_usage(LAB).free}; manifest['cases'].append(entry)
    SQL.save(root/'manifest.json',manifest); print(root,flush=True)
    case=None; cleanup_ok=False
    try:
        case=Case(args,root,root_identity,transfer,peak)
        entry.update(owned_targets=case.receipt['owned_targets'],case_path=str(case.run)); SQL.save(root/'manifest.json',manifest)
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
                def persist(receipt):
                    entry['cleanup']=receipt; SQL.save(root/'manifest.json',manifest)
                cleanup_ok=case.cleanup_partial(persist)
            else:
                case.cleanup()
                entry.update(success=case.receipt.get('success',False),cleanup=case.receipt['cleanup'],receipt_sha256=HELPER.sha(case.run/'manifest.json'))
                cleanup_ok=OWN.cleanup_complete(case.receipt)
            if not args.empty_only:
                require_same_transfer(transfer,read_transfer(args.graph,args.graph_sha256,args.profile,args.commit,args.binary_sha256))
        except Exception as error: entry.update(success=False,cleanup_error=str(error))
        entry['free_after_case']=shutil.disk_usage(LAB).free
        manifest['complete']=bool(entry['success'] and cleanup_ok); SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if manifest['complete'] else 1


if __name__=='__main__': raise SystemExit(main())
