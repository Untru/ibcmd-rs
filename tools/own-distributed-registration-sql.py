"""Own-only retained distributed registration matrix on compact generated DBs.

Only the hash/commit-bound ibcmd-rs performs configuration I/O. SQL clients
seed synthetic application data and inspect/recover exclusively owned lab DBs.
The comparison is a functional own roundtrip, not native apply parity.
"""

import argparse
import base64
from decimal import Decimal
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time
import uuid
import xml.etree.ElementTree as ET


SPEC = importlib.util.spec_from_file_location('forms_matrix', Path(__file__).with_name('own-generated-managed-form-sql.py'))
M = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(M)
SQL, OWN, LAB, REPO, PROFILES = M.SQL, M.OWN, M.LAB, M.REPO, M.PROFILES
require, sha, source_tree, write_tree, replace = M.require, M.sha, M.source_tree, M.write_tree, M.replace
REGISTER, FILES = '_configchngr', '_configchngr_extprops'
REMOTE = (bytes([0x71]) * 16, bytes([0x72]) * 16)
UNRELATED = bytes([0x7a]) * 16


def binary(value):
    if isinstance(value, dict):
        return base64.b64decode(value['binary'], validate=True)
    require(isinstance(value, str) and value.startswith('\\x'), 'unrepresented SQL binary encoding')
    return bytes.fromhex(value[2:])


def relation(snapshot, name):
    found = [(actual, rows) for actual, rows in snapshot['tables'].items() if actual.lower() == name.lower()]
    require(len(found) == 1, f'missing or ambiguous relation {name}')
    return found[0]


def registration_rows(snapshot):
    _, regs = relation(snapshot, REGISTER)
    _, files = relation(snapshot, FILES)
    registrations = {}
    for item in regs:
        row = {name.lower(): value for name, value in item.items()}
        identity = binary(row['_idrref'])
        require(identity not in registrations, 'duplicate registration identity')
        message=row['_messageno']
        if message is not None:
            if isinstance(message,dict): message=message['$exact_decimal']
            number=Decimal(message); require(number==int(number),'nonintegral registration message'); message=int(number)
        registrations[identity] = (binary(row['_nodetref']), binary(row['_noderref']), binary(row['_mdobjid']), message)
    listings = {}
    for item in files:
        row = {name.lower(): value for name, value in item.items()}
        key = (binary(row['_configchngr_idrref']), binary(row['_keyfield']))
        require(key not in listings and key[0] in registrations, 'duplicate or orphan registration file')
        listings[key] = row['_filename']
    return registrations, listings


def descriptor_uuid(value):
    root = ET.fromstring(value)
    require(len(root) == 1, 'ambiguous descriptor')
    return uuid.UUID(root[0].attrib['uuid'])


def quote(name):
    require(re.fullmatch(r'_[A-Za-z0-9_]+', name) or re.fullmatch(r'[A-Za-z0-9_]+', name), 'unexpected physical identifier')
    return name


class Case(OWN.OwnCase):
    def __init__(self, args, root, backend, profile):
        self.public = REPO/'tests/fixtures/1c-fixtures/coverage'/profile/'combined/native'
        self.scaffold = REPO/'tests/fixtures/file-infobase'/('empty-xml-8.3.27' if profile == PROFILES[0] else 'empty-xml-8.5.1')
        super().__init__(args, root, backend, (profile, 'distributed-registration', self.scaffold, self.scaffold, {'source': {}}, {'source': {}}, None))

    def canonical_seed(self):
        tree = source_tree(self.scaffold)
        root = (self.public/'Configuration.xml').read_bytes()
        objects = [('ExchangePlan','CovDistributedInfoBase_true','ExchangePlans'), ('Catalog','CovTemplate','Catalogs')]
        objects.sort(key=lambda item: root.index(('<'+item[0]+'>').encode('utf8')))
        decl = ''.join(f'\t\t\t<{kind}>{name}</{kind}>\r\n' for kind,name,_ in objects)
        tree['Configuration.xml'] = replace(tree['Configuration.xml'], '\t\t</ChildObjects>', decl+'\t\t</ChildObjects>', 'root')
        for kind,name,folder in objects:
            path = f'{folder}/{name}.xml'
            tree[path] = (self.public/path).read_bytes()
        self.catalog = descriptor_uuid(tree['Catalogs/CovTemplate.xml'])
        folder = self.run/'seed-file'
        author = self.run/'seed-author'
        write_tree(author, tree)
        def own(label,*args):
            self.call(label,[self.args.binary,'infobase',*args,'--db-path='+str(folder),'--platform='+self.profile],own=True)
        own('file-create','create','--create-database','--locale=en_US')
        own('file-import','config','import',author)
        own('file-apply','config','apply','--dynamic=disable','--force')
        baseline=self.run/'baseline-source'; own('file-export','config','export',baseline)
        self.receipt['file_seed_bytes']=(folder/'1Cv8.1CD').stat().st_size
        before=source_tree(baseline); new=dict(before)
        path='CommonForms/CovFormType_Managed.xml'; body='CommonForms/CovFormType_Managed/Ext/Form.xml'
        new[path]=(self.public/path).read_bytes()
        new[body]=(self.public/'CommonForms/CovManagedFormTemplate/Ext/Form.xml').read_bytes()
        self.form=descriptor_uuid(new[path]); self.body=str(self.form)+'.0'
        new['Configuration.xml']=replace(new['Configuration.xml'],'\t\t\t<Catalog>CovTemplate</Catalog>','\t\t\t<CommonForm>CovFormType_Managed</CommonForm>\r\n\t\t\t<Catalog>CovTemplate</Catalog>','root membership')
        add=self.run/'add-author'; write_tree(add,new)
        own('file-add-import','config','import',add)
        own('file-add-apply','config','apply','--dynamic=disable','--force')
        canonical=self.run/'added-source'; own('file-add-export','config','export',canonical)
        actual=source_tree(canonical)
        require(set(actual)-set(before)=={path,body} and actual.keys()>=before.keys(), 'own File canonical add changed the declared source roster')
        require(all(actual[name]==before[name] for name in before if name!='Configuration.xml'), 'own File canonical add changed an unrelated source')
        self.receipt['file_seed_sha256']=sha(folder/'1Cv8.1CD'); self.record()
        return baseline,canonical

    def ident(self,name):
        name=quote(name)
        return ('dbo.['+name+']') if self.backend=='mssql' else ('public."'+name+'"')

    def col(self,name):
        name=quote(name)
        return '['+name+']' if self.backend=='mssql' else '"'+name+'"'

    def blob(self,value):
        return '0x'+value.hex() if self.backend=='mssql' else "decode('"+value.hex()+"','hex')"

    def string(self,value):
        return ('N' if self.backend=='mssql' else '')+"'"+value.replace("'","''")+"'"

    def data_sql(self,label,statement):
        db=self.own_db
        self.custody(label+'-custody',db)
        if self.backend=='mssql':
            self.ms(label,f'USE [{db.name}]; SET XACT_ABORT ON; BEGIN TRANSACTION; {statement} COMMIT;')
        else:
            self.pg(label,db.name,'BEGIN; '+statement+' COMMIT;')

    def seed_remote(self,snapshot):
        nodes=[(name,rows) for name,rows in snapshot['tables'].items() if re.fullmatch(r'_node[0-9]+',name,re.I)]
        require(len(nodes)==1 and len(nodes[0][1])==1,'compact seed must have one current Node')
        self.node,rows=nodes[0]; row=rows[0]
        self.node_type=int(self.node[5:]).to_bytes(4,'big')
        columns={name.lower():name for name in row}
        require({'_idrref','_predefinedid','_code','_description'}<=columns.keys(),'incomplete Node identity')
        require(registration_rows(snapshot)==({},{}),'initial register not empty')
        col=[name for name in row if self.backend!='mssql' or name.lower()!='_version']
        statements=[]
        for index,reference in enumerate(REMOTE,1):
            replacements={'_idrref':self.blob(reference),'_predefinedid':self.blob(bytes(16)), '_code':self.string(f'{index:09d}'), '_description':self.string(f'Remote{index}')}
            values=[replacements.get(name.lower(),self.col(name)) for name in col]
            statements.append(f'INSERT INTO {self.ident(self.node)} ({",".join(self.col(name) for name in col)}) SELECT {",".join(values)} FROM {self.ident(self.node)} WHERE {self.col(columns["_predefinedid"])} <> {self.blob(bytes(16))};')
        self.register=relation(snapshot,REGISTER)[0]; self.filelist=relation(snapshot,FILES)[0]
        # Physical column spelling of an empty table is backend-owned, and
        # both generated engines use these exact names.
        def c(name): return self.col(name if self.backend=='mssql' else name.lower())
        reg_columns=','.join(c(name) for name in ('_IDRRef','_NodeTRef','_NodeRRef','_MDObjID','_MessageNo'))
        vals=','.join(self.blob(value) for value in (UNRELATED,self.node_type,REMOTE[0],self.catalog.bytes_le))
        statements.append(f'INSERT INTO {self.ident(self.register)} ({reg_columns}) VALUES ({vals},71);')
        fields=','.join(c(name) for name in ('_ConfigChngR_IDRRef','_KeyField','_FileName'))
        statements.append(f'INSERT INTO {self.ident(self.filelist)} ({fields}) VALUES ({self.blob(UNRELATED)},{self.blob(bytes(4))},{self.string(str(self.catalog)+".0")});')
        self.data_sql('seed-remote-nodes-and-historical-registration',' '.join(statements))

    def equivalent(self,left,right,label):
        delta=SQL.differences(left,right)
        require(delta['catalog_equal'] and not delta['tables_changed'],label+': exact database preimage differs')

    def apply_exact(self,label,staged,extra):
        db=self.own_db
        def attempt(name):
            return self.config(name,db,'config','apply','--dynamic=disable','--force',*extra,accepted=None)
        result=attempt(label)
        if not result.returncode:
            return
        self.equivalent(staged,self.capture(label+'-refused'),label+' refusal')
        require(self.backend=='postgres' and b'55P03' in result.stdout+result.stderr,
                label+' failed; exact stage preserved')
        # A fresh lock attempt is allowed only for the same fully unchanged
        # owned stage, never by weakening the candidate's NOWAIT guard or
        # terminating other sessions. This avoids rebuilding the case on
        # transient catalog/maintenance lock contention.
        self.custody(label+'-retry-custody',db)
        for index in range(30):
            active=self.pg(label+f'-retry-quiet-{index}','postgres',
                           f"SELECT count(*) FROM pg_stat_activity WHERE datname='{db.name}';")
            if active=='0':
                break
            time.sleep(1)
        else:
            raise RuntimeError(label+' remained busy; exact stage preserved')
        self.equivalent(staged,self.capture(label+'-retry-preimage'),label+' retry preimage')
        result=attempt(label+'-retry')
        if result.returncode:
            self.equivalent(staged,self.capture(label+'-retry-refused'),label+' retry refusal')
            raise RuntimeError(label+' retry failed; exact stage preserved')
        self.receipt[label+'-lock-retry']=True; self.record()

    def apply_recover(self,label,staged):
        db=self.own_db; extra=[]; backup=None
        if self.backend=='mssql':
            self.custody(label+'-rehearse-custody',db)
            result=self.call(label+'-rehearse',[self.args.binary,'mssql-config-apply','--platform-profile=platform-'+self.profile,'--server=localhost','--database='+db.name,'--allow-non-lab','--rehearse','--recovery-dir='+str(self.run/(label+'-rehearsal'))],own=True,accepted=None)
            self.equivalent(staged,self.capture(label+'-rehearsed'),label+' rehearsal rollback')
            require(result.returncode==0,label+' rehearsal refused')
            backup=db.directory/(label+'.bak'); require(not backup.exists(),'backup path exists')
            extra=['--recovery-backup='+str(backup)]
        root=self.run/'candidate-data'/'config-apply-recovery'
        previous=set(root.iterdir()) if root.is_dir() else set()
        self.apply_exact(label+'-apply',staged,extra)
        applied=self.capture(label+'-applied'); require(SQL.stage_empty(applied),'stage not consumed')
        if backup is not None:
            require(backup.is_file() and backup.resolve(strict=True).parent==db.directory.resolve(strict=True),'unowned backup')
            self.receipt[label+'-backup-sha256']=sha(backup)
            escaped=str(backup).replace("'","''")
            self.custody(label+'-restore-custody',db)
            self.ms(label+'-verify-backup',f"RESTORE VERIFYONLY FROM DISK=N'{escaped}';")
            require(self.ms(label+'-no-clients',f"SET NOCOUNT ON; SELECT COUNT_BIG(*) FROM sys.dm_exec_sessions WHERE database_id=DB_ID(N'{db.name}');")=='0','owned DB has active clients')
            self.ms(label+'-restore',f"RESTORE DATABASE [{db.name}] FROM DISK=N'{escaped}' WITH REPLACE, RECOVERY;")
            extra=['--i-have-a-backup']
        else:
            artifacts=set(root.iterdir())-previous
            require(len(artifacts)==1,'ambiguous recovery artifact')
            artifact=artifacts.pop().resolve(strict=True)
            require(artifact.parent==root.resolve(strict=True),'unowned recovery artifact')
            self.receipt[label+'-recovery-sha256']=sha(artifact/'manifest.json')
            self.custody(label+'-recover-custody',db)
            self.call(label+'-recover',[self.args.binary,'postgres-config-recover',artifact,'--db-server=127.0.0.1:'+SQL.PG_PORT,'--db-name='+db.name,'--db-user=postgres'],own=True)
        self.equivalent(staged,self.capture(label+'-recovered'),label+' recovery')
        self.apply_exact(label+'-reapply',staged,extra)
        replay=self.capture(label+'-reapplied')
        require(registration_rows(replay)==registration_rows(applied),'replayed registration row identity/value differs')
        return replay

    def verify_registration(self,before,after,label):
        delta=SQL.differences(before,after)
        require(delta['catalog_equal'] and all(name.lower() in (REGISTER,FILES) for name in delta['nonservice_tables_changed']),label+': unrelated application tables or catalog changed')
        regs,files=registration_rows(after)
        target={key:value for key,value in regs.items() if value[2]==self.form.bytes_le}
        require(len(target)==2 and {value[1] for value in target.values()}==set(REMOTE),'missing or extra remote registration')
        require(all(value[0]==self.node_type and value[3] is None for value in target.values()),'incorrect node plan or message')
        require(all(files.get((identity,bytes(4)))==self.body for identity in target),'incorrect registered Form file list')
        require(regs[UNRELATED]==(self.node_type,REMOTE[0],self.catalog.bytes_le,71) and files[(UNRELATED,bytes(4))]==str(self.catalog)+'.0','unrelated historical registration changed')
        self.receipt[label]={'rows':len(regs),'file_rows':len(files),'delta':delta,'success':True}; self.record()
        return target

    def run_case(self):
        baseline,added=self.canonical_seed(); db=self.own_db
        self.create(db); self.config('sql-create',db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',baseline); self.apply('initial-apply',self.capture('initial-staged'))
        initial=self.capture('initial-applied'); self.seed_remote(initial)
        before=self.capture('remote-seeded')
        require(len(relation(before,self.node)[1])==3,'remote Node seed differs')
        self.import_source('add-import',added); staged=self.capture('add-staged'); self.stage_change('add-stage-delta',before,staged)
        after=self.apply_recover('add',staged); rows=self.verify_registration(before,after,'add-registration')
        output=self.run/'add-export'; self.export('add-export',output); require(source_tree(output)==source_tree(added),'add XML roundtrip differs')
        # Alter only the generated registration cohort: a message already
        # selected at node 1 and a missing registration/file at node 2.
        retained=next(key for key,value in rows.items() if value[1]==REMOTE[0]); missing=next(key for key,value in rows.items() if value[1]==REMOTE[1])
        def c(name):return self.col(name if self.backend=='mssql' else name.lower())
        self.data_sql('seed-selected-and-missing-registration',f'UPDATE {self.ident(self.register)} SET {c("_MessageNo")}=7 WHERE {c("_IDRRef")}={self.blob(retained)}; DELETE FROM {self.ident(self.filelist)} WHERE {c("_ConfigChngR_IDRRef")}={self.blob(missing)}; DELETE FROM {self.ident(self.register)} WHERE {c("_IDRRef")}={self.blob(missing)};')
        old=self.capture('inverse-preimage'); self.import_source('remove-import',baseline); staged=self.capture('remove-staged'); self.stage_change('remove-stage-delta',old,staged)
        # Mark one owned remote node, exercise exact refusal, restore only it.
        field=lambda name:c(name)
        node_pred=f'{field("_IDRRef")}={self.blob(REMOTE[1])}'
        self.data_sql('mark-remote',f'UPDATE {self.ident(self.node)} SET {field("_Marked")}={"0x01" if self.backend=="mssql" else "TRUE"} WHERE {node_pred};')
        marked=self.capture('marked-preimage'); extra=['--i-have-a-backup'] if self.backend=='mssql' else []
        rejected=self.config('marked-apply',db,'config','apply','--dynamic=disable','--force',*extra,accepted=None)
        require(rejected.returncode!=0 and b'remote node eligibility is unknown' in rejected.stdout+rejected.stderr,'marked remote node did not reach exact refusal'); self.equivalent(marked,self.capture('marked-refused'),'marked node refusal')
        self.data_sql('unmark-remote',f'UPDATE {self.ident(self.node)} SET {field("_Marked")}={"0x00" if self.backend=="mssql" else "FALSE"} WHERE {node_pred};')
        staged=self.capture('remove-restored-stage')
        reverted=self.apply_recover('remove',staged); final_rows=self.verify_registration(staged,reverted,'remove-registration'); require(retained in final_rows,'retained registration identity replaced')
        output=self.run/'remove-export'; self.export('remove-export',output); require(source_tree(output)==source_tree(baseline),'inverse XML differs')
        self.apply('no-stage-repeat',reverted); self.equivalent(reverted,self.capture('repeated'),'repeat')
        self.receipt['success']=True; self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,required=True); parser.add_argument('--binary-sha256',required=True); parser.add_argument('--commit',required=True)
    parser.add_argument('--backend',choices=('postgres','mssql','all'),default='postgres'); parser.add_argument('--profile',action='append',choices=PROFILES)
    parser.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd')); parser.add_argument('--execute',action='store_true'); parser.add_argument('--confirm-owned-targets',action='store_true'); parser.add_argument('--source-only',action='store_true',help='verify generated own File source, no SQL database created')
    args=parser.parse_args(); require(os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    args.binary=args.binary.resolve(strict=True); require(args.binary.name.lower().startswith('ibcmd-rs') and args.binary.suffix.lower()=='.exe' and sha(args.binary)==args.binary_sha256.lower(),'sealed candidate required')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}; env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30)); require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'wrong candidate identity')
    pointer=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split(); require(len(pointer)==4 and pointer[:2]==['160000','commit'],'fixture link missing')
    fixtures=REPO/'tests/fixtures/1c-fixtures'; require(subprocess.check_output(['git','-C',str(fixtures),'rev-parse','HEAD'],text=True,timeout=30).strip()==pointer[2],'fixture pin mismatch')
    args.native27=args.native85=args.binary; backends=('postgres','mssql') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file() and SQL.PS.is_file(),'MSSQL custody tools unavailable'); args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items():require(sha(LAB/name)==digest,'SQL helper changed')
    else:args.sqlcmd=None
    if 'postgres' in backends:require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PG unavailable')
    profiles=args.profile or PROFILES; free=shutil.disk_usage(LAB).free
    print(json.dumps({'native_source_invocations':0,'profiles':profiles,'backends':backends,'fixture_commit':pointer[2],'free_bytes':free,'eligible':free>=SQL.RESERVE+3*SQL.GIB}),flush=True)
    if not args.execute:return 0
    require(args.confirm_owned_targets and free>=SQL.RESERVE+3*SQL.GIB,'explicit owned DB confirmation and reserve required')
    root=LAB/('own-distributed-registration-'+uuid.uuid4().hex[:10]); root.mkdir(); print(root,flush=True)
    index={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'fixture_commit':pointer[2],'native_source_invocations':0,'runner_sha256':sha(Path(__file__)),'completed':False,'cases':[]}; SQL.save(root/'manifest.json',index)
    for backend in backends:
        for profile in profiles:
            case=Case(args,root,backend,profile)
            try:
                if args.source_only:
                    case.canonical_seed(); case.receipt['source_only']=True; case.receipt['success']=True; case.record()
                else:case.run_case()
            except Exception as error:case.receipt['error']=str(error); case.receipt['success']=False; case.record()
            finally:
                if args.source_only:
                    require(not case.own_db.created,'source-only runner created a SQL database')
                case.cleanup()
            index['cases'].append({'backend':backend,'profile':profile,'success':case.receipt.get('success',False),'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],'manifest_sha256':sha(case.run/'manifest.json')}); SQL.save(root/'manifest.json',index)
    index['completed']=True; SQL.save(root/'manifest.json',index); print('manifest',sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in index['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
