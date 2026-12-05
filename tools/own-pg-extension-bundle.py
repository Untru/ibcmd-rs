"""Own-only PostgreSQL all-extension directory export from frozen graphs (#817).

Independent descriptor semantics and exact hierarchy for each registered child;
no native XML byte-parity claim. Dry run is read-only. Each invocation creates
only one explicitly confirmed, disposable F-lab database per selected profile.
"""
import argparse
import copy
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'named_extension', Path(__file__).with_name('own-pg-named-extension-export.py'))
NAMED = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(NAMED)
UPDATE, PHYS, SQL, OWN, LAB, HELPER = (
    NAMED.UPDATE, NAMED.PHYS, NAMED.SQL, NAMED.OWN, NAMED.LAB, NAMED.HELPER)
require = UPDATE.require

FAILURE_SUFFIX = '\n[ERROR] Экспорт всех расширений конфигурации в XML завершен с ошибкой'
DISTRIBUTED = 'extension inventory: unclassified nonlocal extension in bundle'
OCCUPIED = 'output directory is not empty: {}'
MISSING_CAS = 'failed to read extension {}: active extension CAS row is missing'
# Observe the exact production registry projection, not alphabetical order or
# the witness insertion order. SQL without ORDER BY has no ordering contract.
REGISTRY_PROJECTION = ("SELECT encode(_idrref,'hex'),_extname::text,_extensionorder::bigint,"
    "_extensionusepurpose::bigint,_extensionscope::bigint,_usedindistributedinfobase,"
    "encode(_extensionzippedinfo,'hex'),_masternode::text FROM ONLY public._extensionsinfo;")
HELPER_HASHES = {
    'named_runner_sha256':'c8a5e779e39b1699dccb13efcd12d6ca239977e9bba0210940a3b99b6b127419',
    'update_runner_sha256':'d21fef7c3bd0d8738a371f2fadeb9dc0555b7291ea8c492f5446092e5c9dafb1',
    'custody_runner_sha256':'c8a77636938d3651769970cf772bc88b3a4f32887e4f0433d171b1f0a7346fe0',
}
C_RESERVE = 23 * SQL.GIB


def helper_hashes():
    observed = {key: HELPER.sha(Path(module.__file__)) for key, module in (
        ('named_runner_sha256', NAMED), ('update_runner_sha256', UPDATE),
        ('custody_runner_sha256', PHYS))}
    require(observed == HELPER_HASHES, 'reviewed fixture/custody helper changed')
    return observed


def diagnostic(reason):
    return '[ERROR] '+reason+FAILURE_SUFFIX


def refusal(result, reason):
    require(result.returncode in (-1, 0xffffffff), 'bundle refused with unexpected exit code')
    try:
        text = result.stderr.decode('utf-8').replace('\r\n', '\n').rstrip('\n')
    except UnicodeDecodeError as error:
        raise RuntimeError('invalid bundle refusal diagnostic') from error
    require(text == diagnostic(reason), 'wrong bundle refusal diagnostic')
    return text


def validate_bundle(trees, expected):
    """Each child must satisfy the independent named frozen-graph oracle."""
    require(set(trees) == set(expected), 'bundle child name census differs')
    children = {name: NAMED.validate_source(trees[name], witness)
                for name, witness in sorted(expected.items())}
    return dict(children=children, child_count=len(children),
                file_count=sum(proof['file_count'] for proof in children.values()),
                bytes=sum(proof['bytes'] for proof in children.values()),
                independent_graph_semantics=True, native_xml_byte_parity_claimed=False)


def read_bundle(path, parent_identity, expected):
    """Bind the complete link-free published hierarchy under its saved parent."""
    require(OWN.path_identity(path.parent) == parent_identity, 'owned bundle parent changed')
    root = OWN.path_identity(path)
    require(path.is_dir() and root[0].parent == parent_identity[0], 'unbound bundle directory')
    entries = list(path.iterdir())
    require(len(entries) == len(expected) and {entry.name for entry in entries} == set(expected),
            'bundle child name census differs')
    children = {}
    identities = {}
    for entry in entries:
        tree, identity = NAMED.read_output(entry, root, NAMED.source_members(expected[entry.name]))
        identities[entry.name] = identity
        children[entry.name] = tree
    require(OWN.path_identity(path) == root and OWN.path_identity(path.parent) == parent_identity,
            'owned bundle identity changed while reading')
    require({entry.name for entry in path.iterdir()} == set(expected), 'bundle child census changed')
    for name, identity in identities.items():
        require(OWN.path_identity(path/name) == identity, 'bundle child identity changed while reading')
    return children, root


def corruption_target(tables, expected, order):
    """Choose an exact, uniquely owned last-observed peer's non-root CAS child."""
    require(len(order) >= 2 and len(order) == len(set(order)) and set(order) == set(expected),
            'unbound complete registry scan order')
    registry = UPDATE.registry_rows(tables['_extensionsinfo'])
    require(set(registry) == set(expected), 'registry differs from complete expected bundle')
    name = order[-1]
    digest = expected[name]['role_sha1']
    require(re.fullmatch(r'[0-9a-f]{40}', digest), 'unbound CAS child digest')
    roots = [UPDATE.decode_envelope(UPDATE.bytea(row['_extensionzippedinfo']))['root']
             for row in registry.values()]
    references = [witness[key] for witness in expected.values() for key in ('root_sha1','role_sha1')]
    require(digest not in roots and references.count(digest) == 1, 'unbound/shared CAS child')
    rows = [row for row in tables['configcas'] if row['filename'] == digest]
    require(len(rows) == 1 and rows[0]['partno'] == 0, 'unbound CAS child part census')
    return name, digest, rows


def cross_backend_projection(current, profile):
    """Retain only actual synthetic graph rows; never project a new epoch."""
    proof=UPDATE.validate_graph(current['tables'],profile,initial=False)
    registry=UPDATE.registry_rows(current['tables']['_extensionsinfo'])
    require(all(row['_extensionscope']==1 and row['_usedindistributedinfobase'] is False
                for row in registry.values()), 'retention requires all three local roots')
    require(UPDATE.decode_envelope(UPDATE.bytea(registry[UPDATE.SELECTED]['_extensionzippedinfo']))['active'] is False,
            'retained inactive extension flag differs')
    tables={name:copy.deepcopy(current['tables'][name]) for name in UPDATE.SEED_TABLES}
    require(len(tables['_extensionsinfo'])==3 and len(tables['configcas'])==9,
            'retained synthetic graph census differs')
    return tables,proof


class Case(NAMED.Case):
    def __init__(self,args,root,root_identity,profile,witness,peak):
        super().__init__(args,root,root_identity,profile,witness,peak)
        self.receipt['scope']='own-pg-extension-bundle'
        self.handoff=None

    def empty_import_control(self,current):
        """Actual connected staging admission without seeding any registry."""
        label='import-empty-noop'
        self.require_case_identity()
        path=self.run/(label+'-input'); identity=None
        require(PHYS.absent(path),'owned empty import input already exists')
        baseline={entry.name for entry in self.run.iterdir()}
        try:
            result=self.config(label+'-export',self.own_db,'config','export','all-extensions',path,accepted=None)
            require(result.returncode==0 and not result.stderr,'cannot prepare empty own bundle')
            before,identity=read_bundle(path,self.case_identity,{})
            require(not before,'empty bundle contains children')
            UPDATE.exact_snapshot(current,self.capture(label+'-before'))
            result=self.config(label,self.own_db,'config','import','all-extensions',path,accepted=None)
            stdout=result.stdout.decode('utf-8').replace('\r\n','\n')
            require(result.returncode==0 and not result.stderr
                and stdout=='[INFO] Импорт конфигурации из XML...\n[INFO] Импорт конфигурации из XML успешно завершен\n',
                'empty bundle import did not succeed exactly')
            UPDATE.exact_snapshot(current,self.capture(label+'-after'))
            require(read_bundle(path,self.case_identity,{})==(before,identity),'empty bundle source changed')
            self.receipt[label+'-proof']={'exit':result.returncode,'source_exact':True,'full_sql_census_exact':True,'empty_stage':True}
            self.record()
        finally:
            try: self.clean_output(label+'-cleanup',path,identity)
            finally: self.check_new_stage_paths(label,baseline,path)

    def publish_handoff(self,build):
        """Publish one sized synthetic graph after successful DB/scratch cleanup."""
        require(self.handoff is not None and self.receipt['success'] and OWN.cleanup_complete(self.receipt),
                'cross-backend graph requires completed case and cleanup')
        self.require_case_identity()
        path=self.run/'cross-backend-graph.json'
        identity=None
        if not PHYS.absent(path):
            self.block_output('cross-backend-graph-blocked',path,'retained graph target existed before publication')
            self.receipt['cleanup']['scratch']['complete']=False
            self.receipt['cleanup']['scratch']['retained']['case/'+path.name]=self.receipt['cycle_cleanup']['cross-backend-graph-blocked']
            self.record()
            raise RuntimeError('cross-backend graph target already exists')
        payload={**self.handoff,'profile':self.profile,'build_info':build,
                 'binary_sha256':self.args.binary_sha256.lower(),
                 'comparison_mode':'synthetic_pg_to_mssql_read_only_projection',
                 'native_raw_or_rowversion_parity_claimed':False}
        data=json.dumps(payload,sort_keys=True,ensure_ascii=True,separators=(',',':')).encode('utf-8')
        try:
            with path.open('xb') as stream:
                identity=OWN.path_identity(path)
                require(identity[0].parent==self.case_identity[0],'cross-backend graph escaped case')
                stream.write(data)
            self.require_case_identity()
            require(OWN.path_identity(path)==identity and HELPER.sha(path)==UPDATE.digest(data),
                    'cross-backend graph publication changed')
            require(OWN.path_identity(path)==identity and OWN.path_identity(path.parent)==self.case_identity,
                    'cross-backend graph identity changed while hashing')
            retained={'path':str(path),'bytes':len(data),'sha256':UPDATE.digest(data),
                      'identity':list(map(str,identity)), 'parent_identity':list(map(str,self.case_identity)),
                      'status':'retained for approved MSSQL read-only projection only',
                      'cleanup_trigger':'immediately after consuming the corresponding profile; exact file identity/hash guard',
                      'free_after':shutil.disk_usage(LAB).free}
            self.receipt['cross_backend_graph']=retained
            self.receipt['cleanup']['scratch']['retained']['case/'+path.name]=retained
            self.record()
            return retained
        except (Exception,KeyboardInterrupt):
            self.receipt['success']=False
            try:
                self.clean_output('cross-backend-failed-publication-cleanup',path,identity)
                self.receipt.pop('cross_backend_graph',None)
                self.receipt['cleanup']['scratch']['retained'].pop('case/'+path.name,None)
                self.record()
            except (Exception,KeyboardInterrupt):
                self.receipt['cleanup']['scratch']['complete']=False
                self.receipt['cleanup']['scratch']['retained']['case/'+path.name]=self.receipt.get('cycle_cleanup',{}).get(
                    'cross-backend-failed-publication-cleanup',{'path':str(path),'status':'blocked'})
                self.record()
                raise
            raise

    def bundle_cycle(self,label,current,*,mode='absent',reason=None,expected=None):
        require(re.fullmatch(r'[a-z0-9-]+',label) and mode in ('absent','empty','occupied'),
                'unbound bundle cycle')
        require(mode != 'occupied' or reason is not None, 'occupied positive bundle target')
        expected=self.expected if expected is None else expected
        self.require_case_identity()
        path=self.run/(label+'-export')
        cleanup_label=label+'-output-cleanup'
        if not PHYS.absent(path):
            self.block_output(cleanup_label,path,'bundle target existed before cycle; retained')
            raise RuntimeError('owned bundle target already exists')
        baseline={entry.name for entry in self.run.iterdir()}
        initial=None; owned_identity=None; sentinel={}
        self.receipt[label+'-owned-output']={'path':str(path),'initial_mode':mode,
                                            'free_before':shutil.disk_usage(LAB).free}
        self.record()
        try:
            if mode != 'absent':
                path.mkdir()
                initial=OWN.path_identity(path)
                owned_identity=initial
                if mode=='occupied':
                    sentinel={'occupied.txt':b'own occupied bundle sentinel; do not overwrite\n'}
                    (path/'occupied.txt').write_bytes(sentinel['occupied.txt'])
            result=self.config(label,self.own_db,'config','export','all-extensions',path,accepted=None)
            UPDATE.exact_snapshot(current,self.capture(label+'-after'))
            if reason is None:
                require(result.returncode==0 and not result.stderr,'bundle export failed; inspect receipt')
                trees,identity=read_bundle(path,self.case_identity,expected)
                proof=validate_bundle(trees,expected)
                owned_identity=identity
            else:
                proof={'diagnostic':refusal(result,reason),'no_publication':True}
                if initial is None:
                    require(PHYS.absent(path),'refused bundle published an absent output')
                else:
                    tree,identity=NAMED.read_output(path,self.case_identity,set(sentinel))
                    require(identity==initial and tree==sentinel,'refused bundle changed existing output')
            if owned_identity is not None:
                self.receipt[label+'-owned-output']['deletion_identity']=list(map(str,owned_identity))
            proof.update(mode=mode,full_sql_census_exact=True)
            self.receipt[label+'-proof']=proof
            self.record()
            return proof
        finally:
            try:
                self.clean_output(cleanup_label,path,owned_identity)
            finally:
                self.check_new_stage_paths(label,baseline,path)

    def observed_order(self,label,current):
        self.custody(label+'-custody',self.own_db)
        lines=self.pg(label,self.own_db.name,REGISTRY_PROJECTION,hash_only=True).splitlines()
        fields=[line.split('|') for line in lines]
        require(all(len(row)==8 for row in fields),'unexpected registry projection width')
        registry=UPDATE.registry_rows(current['tables']['_extensionsinfo'])
        order=[row[1] for row in fields]
        require(len(order)==len(registry) and set(order)==set(registry),'registry projection census differs')
        for row in fields:
            stored=registry[row[1]]
            require(row[0]==UPDATE.bytea(stored['_idrref']).hex()
                    and row[6]==UPDATE.bytea(stored['_extensionzippedinfo']).hex(),
                    'registry projection identity differs')
        return order

    def corrupt_last_observed(self,current):
        order=self.observed_order('before-missing-registry-order',current)
        name,digest,rows=corruption_target(current['tables'],self.expected,order)
        self.receipt['missing-child-control']={
            'last_observed_peer':name,'observed_registry_order':order,'missing_sha1':digest,
            'ordering_contract':False,'other_graphs_intact':True}
        self.record()
        self.custody('missing-child-remove-custody',self.own_db)
        count=self.pg('missing-child-remove',self.own_db.name,
            f"WITH removed AS (DELETE FROM ONLY public.configcas WHERE filename='{digest}' AND partno=0 RETURNING 1) SELECT count(*) FROM removed;")
        require(count=='1','missing-child control row census differs')
        try:
            missing=self.capture('missing-child-before')
            UPDATE.require_missing_control(current,missing,digest)
            reason=MISSING_CAS.format(json.dumps(name,ensure_ascii=False))
            require(self.observed_order('missing-child-registry-order',missing)==order,
                    'registry scan order changed before corrupt bundle control')
            self.bundle_cycle('refuse-missing-child-absent',missing,reason=reason)
            require(self.observed_order('missing-child-repeat-registry-order',missing)==order,
                    'registry scan order changed between corrupt bundle controls')
            self.bundle_cycle('refuse-missing-child-empty',missing,mode='empty',reason=reason)
        finally:
            self.custody('missing-child-restore-custody',self.own_db)
            self.pg('missing-child-insert',self.own_db.name,
                    UPDATE.insert_transaction(UPDATE.insert_rows_sql('configcas',rows)),hash_only=True)
            UPDATE.exact_snapshot(current,self.capture('missing-child-restored'))
        self.receipt['missing_control_exact_restored']=True
        self.record()

    def run_case(self):
        require(self.profile in UPDATE.PROFILES and self.backend=='postgres','unbound bundle target')
        self.create(self.own_db)
        self.config('create',self.own_db,'create','--create-database','--locale=ru_RU')
        initial=self.capture('initial')
        require(all(not initial['tables'][name] for name in (*UPDATE.EMPTY_TABLES,*UPDATE.SEED_TABLES)),
                'owned initializer is not an empty settled graph')
        query=self.config('data-separation-list-empty',self.own_db,'config','data-separation','list')
        require(not query.stdout and not query.stderr,'empty separator inventory emitted output')
        UPDATE.exact_snapshot(initial,self.capture('data-separation-list-empty-after'))
        self.receipt['empty_data_separation_proof']={'exit':query.returncode,'stdout_bytes':0,'full_sql_census_exact':True}
        self.record()
        self.bundle_cycle('export-no-extensions',initial,expected={})
        if getattr(self.args,'empty_stage_only',False):
            self.empty_import_control(initial)
            self.receipt.update(success=True,positive_bundles=1,positive_children=0,refusals=0,
                                native_invocations=0,extension_registry_seeded=False)
            self.record()
            return
        current=self.seed(initial)
        self.bundle_cycle('refuse-distributed',current,reason=DISTRIBUTED)
        # Only the supported own public property operation changes the local
        # distributed-use flag. The inactive extension remains in the bundle.
        current=self.update('clear-distributed','used-in-distributed-infobase',False,current)
        selected=UPDATE.registry_rows(current['tables']['_extensionsinfo'])[UPDATE.SELECTED]
        require(selected['_usedindistributedinfobase'] is False and
                UPDATE.decode_envelope(UPDATE.bytea(selected['_extensionzippedinfo']))['active'] is False,
                'localization changed the inactive flag')
        positive=self.bundle_cycle('export-absent',current)
        empty=self.bundle_cycle('export-empty',current,mode='empty')
        require(positive['children']==empty['children'],'absent/empty bundle outputs differ')
        self.bundle_cycle('refuse-occupied',current,mode='occupied',
                          reason=OCCUPIED.format(self.run/'refuse-occupied-export'))
        self.corrupt_last_observed(current)
        replay=self.bundle_cycle('export-restored',current)
        require(replay['children']==positive['children'],'restored bundle differs after corruption control')
        if self.args.retain_cross_backend_graph:
            tables,proof=cross_backend_projection(current,self.profile)
            self.handoff={'tables':tables,'graph_proof':proof,'witness_proof':self.witness['proof'],
                          'seed_proof':self.receipt['seed_proof'],
                          'update_proof':self.receipt['clear-distributed-proof'],
                          'post_update_snapshot_sha256':self.receipt['snapshots']['clear-distributed-after'],
                          'post_update_scope_catalog_sha256':self.receipt['clear-distributed-after_scope_catalog_sha256'],
                          'restored_exact':True}
        self.receipt.update(success=True,positive_bundles=4,positive_children=9,refusals=4,
                            native_invocations=0,frozen_descriptor_graph_oracle=True,
                            native_xml_byte_parity_claimed=False)
        self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',required=True,type=Path)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    parser.add_argument('--profile',action='append',choices=UPDATE.PROFILES)
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    parser.add_argument('--retain-cross-backend-graph',action='store_true',
                        help='retain only the approved synthetic post-update graph until MSSQL consumes it')
    parser.add_argument('--empty-stage-only',action='store_true',
                        help='test actual connected empty import without any registry seed')
    args=parser.parse_args()
    require(not (args.empty_stage_only and args.retain_cross_backend_graph),'incompatible empty staging and graph retention')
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
    helpers=helper_hashes()
    profiles=args.profile or UPDATE.PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    witnesses={profile:UPDATE.read_oracle(profile) for profile in profiles}
    expected={p:NAMED.expectations(witnesses[p]['tables'],p) for p in profiles}
    peak=3*SQL.GIB
    eligible=(shutil.disk_usage(LAB).free>=SQL.RESERVE+peak
              and shutil.disk_usage('C:/').free>=C_RESERVE)
    print(json.dumps({'profiles':list(profiles),'native_invocations':0,'eligible':eligible,
                      'witnesses':{p:w['proof'] for p,w in witnesses.items()},'expected':expected}),flush=True)
    if not args.execute: return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-pg-extension-bundle-'+uuid.uuid4().hex)
    root.mkdir(); identity=OWN.path_identity(root)
    require(identity[0].parent==OWN.path_identity(LAB)[0],'run escaped lab root')
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),
              **helpers,'native_invocations':0,'complete':False,
              'reserve_bytes':SQL.RESERVE,'peak_bytes':peak,'c_reserve_bytes':C_RESERVE,'cases':[]}
    print(root,flush=True)
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        entry={'backend':'postgres','profile':profile,'success':False,'free_before_case':shutil.disk_usage(LAB).free,
               'c_free_before_case':shutil.disk_usage('C:/').free}
        manifest['cases'].append(entry); SQL.save(root/'manifest.json',manifest)
        case=None; cleanup_ok=False; interrupted=False
        try:
            require(entry['free_before_case']>=SQL.RESERVE+peak,'next case exceeds reserve')
            require(entry['c_free_before_case']>=C_RESERVE,'C: reserve below required floor')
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
                    cleanup_ok=OWN.cleanup_complete(case.receipt)
                    if cleanup_ok and case.receipt.get('success') and args.retain_cross_backend_graph:
                        entry['cross_backend_graph']=case.publish_handoff(build)
                    entry.update(success=case.receipt.get('success',False),cleanup=case.receipt['cleanup'],
                                 receipt_sha256=HELPER.sha(case.run/'manifest.json'))
            except Exception as error:
                entry.update(success=False,cleanup_error=str(error))
                if case is not None and case.prepared:
                    entry['cleanup']=case.receipt.get('cleanup',{})
                    if 'cross_backend_graph' in case.receipt:
                        entry['cross_backend_graph']=case.receipt['cross_backend_graph']
                    if (case.run/'manifest.json').is_file():
                        entry['receipt_sha256']=HELPER.sha(case.run/'manifest.json')
            entry['free_after_case']=shutil.disk_usage(LAB).free
            entry['c_free_after_case']=shutil.disk_usage('C:/').free
            SQL.save(root/'manifest.json',manifest)
        if interrupted or not cleanup_ok or not entry['success']:
            print('case stopped; no retry',root/'manifest.json',flush=True)
            return 1
    manifest['complete']=True; SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0


if __name__=='__main__': raise SystemExit(main())
