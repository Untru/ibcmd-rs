"""Same-stage SQL oracle for the compact retained root-leaf cohort (#817).

Dry-run by default. Every SQL write targets a unique disposable database
whose physical custody is verified under F. Native and candidate apply
start from cloned copies of *one* actual native ConfigSave stage. Raw
synthetic snapshots stay in the local laboratory, never in Git.
"""
import argparse
import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
import zlib

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('file_lifecycle', Path(__file__).with_name('native-role-lifecycle.py'))
fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture)
form_spec = importlib.util.spec_from_file_location('common_form_lifecycle', Path(__file__).with_name('native-common-form-lifecycle.py'))
common_form = importlib.util.module_from_spec(form_spec)
form_spec.loader.exec_module(common_form)
GIB = 1024**3
MIB = 1024**2
RESERVE = 20 * GIB
ROOT = Path('F:/ibcmd-autonomy-817')
PS = Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe')
PG = Path('C:/Program Files/PostgreSQL/18.1-2.1C/bin/psql.exe')
PG_PORT = '35818'
PG_ROOT = ROOT / 'pg-ddl/cluster-native'
SQL_HELPERS = {
    'sql_probe.ps1': 'ce5f9b5392a4b094bc753530822edfd8e31c10e390f606148883aee8b1a7b601',
    'sql_snapshot.ps1': 'fde6e7e3709d458fe2998f41ba67110a23723f092f1a544ee0d5a7dae13062d3',
    'sql-additional-index-catalog.ps1': 'ae5f18a687fef89786455c33756df5b63baf7d5e3c0ae46a22260f5768ef8fbc',
}
SERVICE_TABLES = frozenset(('config', 'configsave', 'params', 'files'))
REGISTRY = '1a621f0f-5568-4183-bd9f-f6ef670e7090.si'
ROLE_CASES = frozenset({case for case,*_ in fixture.CASES}|set(fixture.FIRST_CASES)|{fixture.RETAINED_BODY_CASE})
COMMON_FORM_CASES = {f'common-form-{mode}-{stage}': (mode, stage) for mode in ('composition','presentation') for stage in ('body','flags','remove')}
PG_CENSUS = r"""BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SELECT format('SELECT json_build_object(''kind'',''table'',''name'',%L,''rows'',coalesce(json_agg(row_to_json(r)),''[]''::json)) FROM ONLY public.%I r;',relname,relname) FROM pg_class WHERE relnamespace='public'::regnamespace AND relkind='r' ORDER BY relname
\gexec
SELECT json_build_object('kind','catalog','columns',coalesce(json_agg(row_to_json(c) ORDER BY c.table_name,c.ordinal_position),'[]'::json)) FROM (SELECT table_schema,table_name,column_name,ordinal_position,column_default,is_nullable,data_type,character_maximum_length,character_octet_length,numeric_precision,numeric_precision_radix,numeric_scale,datetime_precision,interval_type,interval_precision,character_set_schema,character_set_name,collation_schema,collation_name,domain_schema,domain_name,udt_schema,udt_name,is_identity,identity_generation,identity_start,identity_increment,identity_maximum,identity_minimum,identity_cycle,is_generated,generation_expression FROM information_schema.columns WHERE table_schema='public')c;
SELECT json_build_object('kind','catalog','indexes',coalesce(json_agg(row_to_json(i) ORDER BY i.tablename,i.indexname),'[]'::json)) FROM pg_indexes i WHERE schemaname='public';
COMMIT;
"""


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def save(path, data):
    temp = path.with_suffix('.tmp')
    temp.write_text(json.dumps(data, indent=2, sort_keys=True, ensure_ascii=False), encoding='utf8')
    temp.replace(path)


def reserve():
    require(shutil.disk_usage(ROOT).free >= RESERVE, 'F: SQL laboratory reserve below 20 GiB')


def canonical(data):
    return json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(',', ':'))


def read_json(text):
    # Do not silently round database numeric values through Python floats.
    return json.loads(text, parse_float=lambda exact: {'$exact_decimal':exact})


def table_rows(snapshot):
    return {name: sorted(canonical(row) for row in rows) for name, rows in snapshot['tables'].items()}


def mssql_snapshot(raw, catalog):
    tables = {}
    for table in raw:
        columns = [c['name'] for c in table['columns']]
        require(table['name'] not in tables, 'duplicate MSSQL table')
        tables[table['name']] = [dict(zip(columns, row, strict=True)) for row in table['rows']]
    return {'tables': tables, 'catalog': catalog}


def stage_empty(snapshot):
    tables = [rows for name, rows in snapshot['tables'].items() if name.lower()=='configsave']
    require(len(tables)==1,'missing or ambiguous ConfigSave census')
    return not tables[0]


def service_payloads(snapshot):
    """Keep every payload digest and size/attributes; report, never ignore,
    any unequal service payload (including nondeterministic epochs)."""
    result = {}
    for table, rows in snapshot['tables'].items():
        if table.lower() not in SERVICE_TABLES:
            continue
        values = {}
        for row in rows:
            fields = {k.lower(): v for k, v in row.items()}
            key = (fields['filename'].lower(), fields['partno'])
            require(key not in values, 'duplicate physical service identity')
            binary = fields['binarydata']
            if isinstance(binary, dict):
                packed = base64.b64decode(binary['binary'], validate=True)
            else:
                require(isinstance(binary, str) and binary.startswith('\\x'), 'unknown PG bytea spelling')
                packed = bytes.fromhex(binary[2:])
            values[key] = (fields['datasize'], fields['attributes'], len(packed), hashlib.sha256(packed).hexdigest())
        result[table.lower()] = values
    require(set(result) == SERVICE_TABLES, 'incomplete configuration storage census')
    return result


def differences(left, right):
    a, b = table_rows(left), table_rows(right)
    x, y = service_payloads(left), service_payloads(right)
    return {
        'tables_changed': sorted(k for k in a.keys() | b.keys() if a.get(k) != b.get(k)),
        'nonservice_tables_changed': sorted(k for k in a.keys() | b.keys() if k.lower() not in SERVICE_TABLES and a.get(k) != b.get(k)),
        'catalog_equal': left['catalog'] == right['catalog'],
        'service_payload_changes': {table: sorted([list(key) for key in x[table].keys() | y[table].keys() if x[table].get(key) != y[table].get(key)]) for table in sorted(SERVICE_TABLES)},
    }


def param_plain(snapshot, name):
    params=[rows for name,rows in snapshot['tables'].items() if name.lower()=='params']
    require(len(params)==1,'missing or ambiguous Params table')
    parts=[]
    for row in params[0]:
        fields={k.lower():v for k,v in row.items()}
        if fields['filename'].lower()!=name:
            continue
        binary=fields['binarydata']
        if isinstance(binary,dict):
            packed=base64.b64decode(binary['binary'],validate=True)
        else:
            require(isinstance(binary,str) and binary.startswith('\\x'),'unknown registry bytea')
            packed=bytes.fromhex(binary[2:])
        parts.append((fields['partno'],packed))
    parts.sort()
    require(parts and [part for part,_ in parts]==list(range(len(parts))), 'incomplete registry parts')
    decoder=zlib.decompressobj(-15)
    plain=decoder.decompress(b''.join(data for _,data in parts))+decoder.flush()
    require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail,'invalid complete registry stream')
    return plain


def registry_plain(snapshot):
    return param_plain(snapshot, REGISTRY)


def common_form_caches(snapshot):
    return {kind: hashlib.sha256(param_plain(snapshot, name)).hexdigest() for kind, name in common_form.CACHES.items()}


def dbnames_payloads(snapshot):
    names = {key: value for key, value in service_payloads(snapshot)['params'].items() if key[0] in common_form.NAME_ROWS}
    require({key[0] for key in names} == common_form.NAME_ROWS, 'missing DBNames generation rows')
    for name in common_form.NAME_ROWS:
        parts = sorted(part for key, part in names if key == name)
        require(parts == list(range(len(parts))), 'incomplete DBNames parts')
    return names


def no_assigned_users(snapshot):
    counts={}
    for table in ('v8users','v8userpwdplcs','v8usersmatkeys','_usersworkhistory'):
        rows=[rows for name,rows in snapshot['tables'].items() if name.lower()==table]
        require(len(rows)==1, f'absent or ambiguous Role security relation: {table}')
        counts[table]=len(rows[0])
    require(not any(counts.values()), 'Role oracle seed is not an empty-user control')
    return counts


class Owned:
    def __init__(self, backend):
        self.id = uuid.uuid4().hex[:8]
        self.name = ('ibcmd817_registry_' if backend == 'postgres' else 'ibcmd_rs_autonomy_817_') + self.id
        self.directory = ROOT / 'sql' / self.id
        self.created = False


class Case:
    def __init__(self, args, root, cache, backend, profile, case, source, entry, target, target_entry, donor):
        reserve()
        self.args, self.backend, self.profile = args, backend, profile
        self.run = root / f'{backend}-{profile}-{case}'
        self.run.mkdir()
        self.cache = cache
        self.temp = self.run / 'tmp'
        self.temp.mkdir()
        self.native = args.native27 if profile == fixture.PROFILES[0] else args.native85
        self.source, self.entry, self.case = source, entry, case
        self.target, self.target_entry = target, target_entry
        self.donor=donor
        self.native_db, self.own_db = Owned(backend), Owned(backend)
        self.env = dict(os.environ, TEMP=str(self.temp), TMP=str(self.temp), LANG='en_US.UTF-8', PGPORT=PG_PORT, PGCONNECTTIMEOUT='5', PGCLIENTENCODING='UTF8')
        self.receipt = {'backend': backend, 'profile': profile, 'case': case, 'source_identities': entry['source'], 'native_sha256': fixture.sha(self.native), 'steps': [], 'snapshots': {}, 'cleanup': {}, 'owned_targets': {label:{'database':db.name,'directory':str(db.directory) if backend=='mssql' else None} for label,db in [('native',self.native_db),('candidate',self.own_db)]}}
        self.record()

    def record(self):
        save(self.run / 'manifest.json', self.receipt)

    def call(self, label, argv, *, stdin=None, own=False, cleanup=False, accepted=(0,), hash_only=False):
        if not cleanup:
            reserve()
        require(not any(r['label'] == label for r in self.receipt['steps']), 'duplicate receipt label')
        env = self.env.copy()
        if own:
            env['PATH'] = ''
            for key in list(env):
                if key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_')):
                    del env[key]
        start = time.monotonic()
        proc = subprocess.run([str(a) for a in argv], cwd=self.run, env=env, input=stdin,
                              stdin=subprocess.DEVNULL if stdin is None else None,
                              capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
        self.receipt['steps'].append({'label': label, 'exit': proc.returncode, 'seconds': round(time.monotonic()-start, 3),
                                      'stdout_sha256': hashlib.sha256(proc.stdout).hexdigest(), 'stderr_sha256': hashlib.sha256(proc.stderr).hexdigest()})
        if not hash_only:
            (self.run / (label + '.stdout')).write_bytes(proc.stdout)
            (self.run / (label + '.stderr')).write_bytes(proc.stderr)
        self.record()
        print(self.backend, self.profile, self.case, label, proc.returncode, flush=True)
        if accepted is not None:
            require(proc.returncode in accepted, f'{label} refused; inspect local receipt')
        return proc

    def pg(self, label, db, sql, *, cleanup=False, hash_only=False):
        require(re.fullmatch(r'postgres|ibcmd817_registry_[0-9a-f]{8}', db), 'unowned PG target')
        return self.call(label, [PG, '-w', '-h', '127.0.0.1', '-p', PG_PORT, '-U', 'postgres', '-d', db, '-X', '-v', 'ON_ERROR_STOP=1', '-A', '-t', '-q', '-f', '-'], stdin=sql.encode('utf8'), cleanup=cleanup, hash_only=hash_only).stdout.decode('utf8').strip()

    def bind_pg(self, label, cleanup=False):
        require(Path(self.pg(label, 'postgres', 'SHOW data_directory;', cleanup=cleanup)).resolve() == PG_ROOT.resolve(), 'PG cluster outside the owned F lab')

    def ms(self, label, sql, *, cleanup=False):
        return self.call(label, [self.args.sqlcmd, '-S', 'localhost', '-E', '-C', '-b', '-h', '-1', '-W', '-Q', sql], cleanup=cleanup).stdout.decode('utf8', 'replace').strip()

    def ms_helper(self, label, db, operation, cleanup=False):
        require(db.directory.resolve().parent == (ROOT / 'sql').resolve(), 'MSSQL directory outside the lab')
        return self.call(label, [PS, '-NoProfile', '-NonInteractive', '-File', ROOT/'sql_probe.ps1', '-Operation', operation, '-Database', db.name, '-Directory', db.directory], cleanup=cleanup)

    def custody(self, label, db, cleanup=False):
        require(db.created, 'unowned SQL database')
        if self.backend == 'postgres':
            self.bind_pg(label+'-cluster', cleanup)
            require(self.pg(label+'-db', 'postgres', f"SELECT count(*) FROM pg_database WHERE datname='{db.name}';", cleanup=cleanup) == '1', 'owned PG base absent')
        else:
            self.ms_helper(label, db, 'inspect', cleanup)

    def create(self, db):
        if self.backend == 'postgres':
            self.bind_pg('pg-cluster-create')
            require(self.pg('pg-absent', 'postgres', f"SELECT count(*) FROM pg_database WHERE datname='{db.name}';") == '0', 'PG base exists')
            self.pg('pg-create', 'postgres', f'CREATE DATABASE {db.name};')
        else:
            db.directory.mkdir()
            self.ms_helper('ms-create', db, 'create')
        db.created = True
        self.custody('created-custody', db)

    def clone_stage(self):
        src, dst = self.native_db, self.own_db
        self.custody('clone-source-custody', src)
        if self.backend == 'postgres':
            require(self.pg('pg-clone-absent', 'postgres', f"SELECT count(*) FROM pg_database WHERE datname='{dst.name}';") == '0', 'candidate PG exists')
            require(self.pg('pg-clone-clients', 'postgres', f"SELECT count(*) FROM pg_stat_activity WHERE datname='{src.name}';") == '0', 'template base has clients')
            self.pg('pg-clone', 'postgres', f'CREATE DATABASE {dst.name} TEMPLATE {src.name};')
        else:
            dst.directory.mkdir()
            require(self.ms('ms-clone-absent', f"SET NOCOUNT ON; SELECT count(*) FROM sys.databases WHERE name=N'{dst.name}';") == '0', 'candidate MSSQL exists')
            backup = src.directory / 'stage.bak'
            require(not backup.exists(), 'stage backup exists')
            q = lambda p: str(p).replace("'", "''")
            self.ms('ms-backup-stage', f"BACKUP DATABASE [{src.name}] TO DISK=N'{q(backup)}' WITH COPY_ONLY,CHECKSUM;")
            self.receipt['stage_backup_sha256'] = fixture.sha(backup)
            self.record()
            self.ms('ms-clone-stage', f"RESTORE DATABASE [{dst.name}] FROM DISK=N'{q(backup)}' WITH MOVE N'{src.name}_data' TO N'{q(dst.directory/'data.mdf')}', MOVE N'{src.name}_log' TO N'{q(dst.directory/'log.ldf')}', RECOVERY;")
        dst.created = True
        self.custody('clone-target-custody', dst)

    def connection(self, db, own):
        if self.backend == 'postgres':
            return ['--dbms=PostgreSQL','--db-server=127.0.0.1'+(':'+PG_PORT if own else ''),'--db-name='+db.name,'--db-user=postgres']
        return ['--dbms=MSSQLServer','--db-server=localhost','--db-name='+db.name]+(['--trust-server-certificate'] if own else [])

    def config(self, label, db, *args, own=False, accepted=(0,)):
        if not own and any(str(arg).lower() in ('import', 'export', 'load', 'save') for arg in args):
            raise RuntimeError('Native source I/O is disabled; use the verified ibcmd-rs candidate')
        self.custody(label+'-custody', db)
        data = self.run / 'candidate-data' if own else self.cache
        tool = self.args.binary if own else self.native
        return self.call(label, [tool, 'infobase', *args, *self.connection(db, own), '--data='+str(data), *(['--platform='+self.profile] if own else [])], own=own, accepted=accepted)

    def snapshot(self, label, db):
        self.custody(label+'-custody', db)
        if self.backend == 'mssql':
            raw = db.directory/(label+'-rows.json')
            catalog = db.directory/(label+'-catalog.json')
            self.call(label+'-rows',[PS,'-NoProfile','-NonInteractive','-File',ROOT/'sql_snapshot.ps1','-Database',db.name,'-Output',raw], hash_only=True)
            self.call(label+'-catalog',[PS,'-NoProfile','-NonInteractive','-File',ROOT/'sql-additional-index-catalog.ps1','-Database',db.name,'-Directory',db.directory,'-Output',catalog], hash_only=True)
            result = mssql_snapshot(read_json(raw.read_text(encoding='utf-8-sig')),read_json(catalog.read_text(encoding='utf-8-sig')))
        else:
            lines = [read_json(line) for line in self.pg(label+'-census',db.name,PG_CENSUS,hash_only=True).splitlines() if line]
            result = {'tables':{x['name']:x['rows'] for x in lines if x['kind']=='table'},'catalog':{k:v for x in lines if x['kind']=='catalog' for k,v in x.items() if k!='kind'}}
        path = self.run/(label+'.snapshot.json')
        save(path,result)
        self.receipt['snapshots'][label]=fixture.sha(path)
        self.record()
        return result

    def run_case(self):
        self.create(self.native_db)
        src, dst = self.native_db, self.own_db
        self.config('own-initialize',src,'create','--create-database','--locale=en_US',own=True)
        self.config('native-initial-import',src,'config','import',self.source/'source')
        self.config('native-initial-apply',src,'config','apply','--dynamic=disable','--force')
        before = self.snapshot('before',src)
        edit = self.run/'edited'
        original_source=self.run/'native-before-export'
        self.config('native-export-before',src,'config','export',original_source)
        source_tree=lambda path:{n:h for n,h in fixture.tree(path).items() if n!='ConfigDumpInfo.xml'}
        role=self.case in ROLE_CASES
        form_case=COMMON_FORM_CASES.get(self.case)
        role_source,role_entry,role_target,role_target_entry=self.source,self.entry,self.target,self.target_entry
        if role:
            self.receipt['empty_security_seed']=no_assigned_users(before)
        if self.case in fixture.FIRST_CASES:
            # Derive the genuine native role-free preimage within this
            # database timeline, rather than using malformed historical
            # roles-all Config.versions captures as an ordinary stage.
            setup=self.run/'first-role-setup'
            setup.mkdir()
            removal=setup/'remove-last'
            expected_setup,changed_setup=fixture.prepare_role_edit('remove-last-role',self.source,self.entry,self.source,self.entry,None,original_source,removal,setup)
            self.config('native-remove-last-import',src,'config','import',removal)
            self.config('native-remove-last-apply',src,'config','apply','--dynamic=disable','--force')
            role_free=self.snapshot('native-role-free',src)
            setup_changes=differences(before,role_free)
            require(stage_empty(role_free) and setup_changes['catalog_equal'] and not setup_changes['nonservice_tables_changed'],'native role-free setup changed unrelated data or schema')
            no_assigned_users(role_free)
            role_source=self.run/'role-free'
            role_source.mkdir()
            original_source=role_source/'source'
            self.config('native-role-free-export',src,'config','export',original_source)
            require(fixture.role_root_signature(original_source)[:2]==([],[]),'native setup still has Role/default references')
            require(not fixture.role_export_differences(removal,original_source,expected_setup,source_tree(original_source),changed_setup),'native role-free setup differs from controlled source')
            before=role_free
            role_entry={'source':fixture.tree(original_source)}
            role_target,role_target_entry=role_source,role_entry
            self.receipt['role_free_setup']=setup_changes
        original=source_tree(original_source)
        membership=self.case in fixture.REGISTRY_ONLY_CASES
        if role:
            expected,changed=fixture.prepare_role_edit(self.case,role_source,role_entry,role_target,role_target_entry,self.donor,original_source,edit,self.run)
        elif form_case:
            expected=common_form.create_source(original_source,edit,form_case[1],self.profile)
        elif membership:
            fixture.prepare_membership_export(self.case,self.source,self.entry,self.target,self.target_entry,edit,original_source)
        else:
            shutil.copytree(original_source,edit)
            relative,old,new=fixture.RETAINED_DESCRIPTORS[self.case]
            p=edit/relative
            p.write_bytes(fixture.replace_bytes_once(p.read_bytes(),old,new))
        edited=fixture.tree(edit)
        if form_case:
            actual_changed=common_form.source_delta(original,source_tree(edit))
            stage=form_case[1]
            paths=({common_form.BODY} if stage=='body' else {common_form.BODY,common_form.DESCRIPTOR} if stage=='flags' else
                   {'Configuration.xml'}|{name for name in original if name.startswith('CommonForms/')})
            require(set(actual_changed)==paths and source_tree(edit)==expected,'unexpected CommonForm source delta')
        else:
            actual_changed=fixture.verified_delta(self.case,original,source_tree(edit))
        if role:
            require(changed==actual_changed, 'canonical Role edit changed a different path census')
        changed=actual_changed
        if not membership and not role and not form_case:
            require(changed==[relative], 'unexpected source delta')
        self.receipt['changed_source_paths']=changed
        self.receipt['edited_source']=edited
        self.config('native-import-edit',src,'config','import',edit)
        staged=self.snapshot('native-stage',src)
        self.clone_stage()
        clone=self.snapshot('candidate-stage',dst)
        self.receipt['clone_difference']=differences(staged,clone)
        require(not self.receipt['clone_difference']['tables_changed'] and self.receipt['clone_difference']['catalog_equal'], 'candidate clone is not the same stage')
        if self.backend=='mssql' and not self.args.keep_stage_backup:
            backup=src.directory/'stage.bak'
            require(backup.resolve().parent==src.directory.resolve() and fixture.sha(backup)==self.receipt['stage_backup_sha256'], 'temporary stage backup custody differs')
            backup.unlink()
            self.receipt['temporary_stage_backup_removed']=True
        self.config('native-apply-edit',src,'config','apply','--dynamic=disable','--force')
        native=self.snapshot('native-applied',src)
        self.config('native-export-after',src,'config','export',self.run/'native-export')
        self.config('native-repeat',src,'config','apply','--dynamic=disable','--force')
        repeated=self.snapshot('native-repeat',src)
        self.receipt['native_transition']=differences(before,native)
        self.receipt['native_repeat']=differences(native,repeated)
        self.receipt['native_stage_empty']=stage_empty(native)
        if role:
            self.receipt['native_role_semantic_differences']=fixture.role_export_differences(edit,self.run/'native-export',expected,source_tree(self.run/'native-export'),changed)
        if form_case:
            self.receipt['native_form_caches']=common_form_caches(native)
        self.receipt['native_reference_complete']=True
        self.record()
        own=self.config('candidate-apply-edit',dst,'config','apply','--dynamic=disable','--force',own=True,accepted=None)
        candidate=self.snapshot('candidate-applied',dst)
        self.receipt['candidate_apply_exit']=own.returncode
        if own.returncode:
            self.receipt['refusal_difference']=differences(clone,candidate)
            self.receipt['refusal_preserved_stage']=not self.receipt['refusal_difference']['tables_changed'] and self.receipt['refusal_difference']['catalog_equal']
            self.receipt['strict_pass']=False
            self.record()
            return
        self.config('candidate-export-after',dst,'config','export',self.run/'candidate-export',own=True)
        self.config('candidate-repeat',dst,'config','apply','--dynamic=disable','--force',own=True)
        second=self.snapshot('candidate-repeat',dst)
        compare=differences(native,candidate)
        self.receipt['candidate_vs_native']=compare
        self.receipt['candidate_repeat']=differences(candidate,second)
        self.receipt['candidate_stage_empty']=stage_empty(candidate)
        self.receipt['source_equal']=source_tree(self.run/'native-export')==source_tree(self.run/'candidate-export')=={n:h for n,h in edited.items() if n!='ConfigDumpInfo.xml'}
        if role:
            self.receipt['native_candidate_source_equal']=source_tree(self.run/'native-export')==source_tree(self.run/'candidate-export')
            self.receipt['candidate_role_semantic_differences']=fixture.role_export_differences(edit,self.run/'candidate-export',expected,source_tree(self.run/'candidate-export'),changed)
            self.receipt['registry_plain_equal']=registry_plain(native)==registry_plain(candidate)
        if form_case:
            self.receipt['native_candidate_source_equal']=source_tree(self.run/'native-export')==source_tree(self.run/'candidate-export')
            self.receipt['candidate_form_caches']=common_form_caches(candidate)
            self.receipt['form_caches_plain_equal']=self.receipt['native_form_caches']==self.receipt['candidate_form_caches']
        # Standalone own-source preparation as well as the cloned native
        # stage: reverse precisely the same property from the candidate's
        # canonical export and verify the complete initial source tree.
        reverse=self.run/'candidate-reverse-source'
        if membership or role or form_case:
            shutil.copytree(original_source,reverse)
        else:
            shutil.copytree(self.run/'candidate-export',reverse)
            path=reverse/relative
            path.write_bytes(fixture.replace_bytes_once(path.read_bytes(),new,old))
        require(source_tree(reverse)==original, 'reverse source differs outside the controlled change')
        self.config('candidate-reverse-import',dst,'config','import',reverse,own=True)
        prepared=self.snapshot('candidate-reverse-stage',dst)
        self.receipt['reverse_preparation']=differences(second,prepared)
        self.receipt['reverse_preparation_only_stage']=self.receipt['reverse_preparation']['catalog_equal'] and {name.lower() for name in self.receipt['reverse_preparation']['tables_changed']}=={'configsave'}
        self.config('candidate-reverse-apply',dst,'config','apply','--dynamic=disable','--force',own=True)
        reverted=self.snapshot('candidate-reverse-applied',dst)
        self.config('candidate-reverse-export',dst,'config','export',self.run/'candidate-reverse-export',own=True)
        self.receipt['reverse_application']=differences(second,reverted)
        self.receipt['own_source_roundtrip']=source_tree(self.run/'candidate-reverse-export')==source_tree(reverse) and self.receipt['reverse_preparation_only_stage'] and not self.receipt['reverse_application']['nonservice_tables_changed'] and self.receipt['reverse_application']['catalog_equal'] and stage_empty(reverted)
        if membership or role:
            restored=differences(before,reverted)
            self.receipt['reverse_registry_equal']=REGISTRY not in {name for name,_ in restored['service_payload_changes']['params']}
            if role:
                self.receipt['reverse_registry_plain_equal']=registry_plain(before)==registry_plain(reverted)
            self.receipt['own_source_roundtrip'] &= self.receipt['reverse_registry_equal'] and not restored['nonservice_tables_changed'] and restored['catalog_equal']
        if form_case:
            restored=differences(before,reverted)
            self.receipt['reverse_form_caches_plain_equal']=common_form_caches(before)==common_form_caches(reverted)
            self.receipt['reverse_registry_equal']=REGISTRY not in {name for name,_ in restored['service_payload_changes']['params']}
            self.receipt['form_dbnames_unchanged']=dbnames_payloads(before)==dbnames_payloads(native)==dbnames_payloads(candidate)==dbnames_payloads(reverted)
            self.receipt['form_logical_pass']=(self.receipt['source_equal'] and self.receipt['own_source_roundtrip'] and self.receipt['native_stage_empty'] and self.receipt['candidate_stage_empty'] and self.receipt['form_caches_plain_equal'] and self.receipt['reverse_form_caches_plain_equal'] and self.receipt['form_dbnames_unchanged'] and self.receipt['native_transition']['catalog_equal'] and not self.receipt['native_transition']['nonservice_tables_changed'] and compare['catalog_equal'] and not compare['nonservice_tables_changed'] and not restored['nonservice_tables_changed'] and restored['catalog_equal'] and not self.receipt['candidate_repeat']['tables_changed'] and self.receipt['candidate_repeat']['catalog_equal'])
        params_changed={name for name,_ in compare['service_payload_changes']['params']}
        self.receipt['registry_equal']=REGISTRY not in params_changed
        self.receipt['dbnames_equal']=not params_changed.intersection({'dbnames','dbnamesversion-dbnames'})
        self.receipt['stable_roundtrip']=self.receipt['source_equal'] and self.receipt['own_source_roundtrip'] and self.receipt['native_stage_empty'] and self.receipt['candidate_stage_empty'] and compare['catalog_equal'] and not compare['nonservice_tables_changed'] and not compare['service_payload_changes']['config'] and self.receipt['registry_equal'] and self.receipt['dbnames_equal'] and not self.receipt['candidate_repeat']['tables_changed']
        # Strong raw parity remains unproven until every observed difference
        # (including service clocks and randomly renewed epochs) is classified.
        self.receipt['strict_pass']=self.receipt['stable_roundtrip'] and not compare['tables_changed'] and not self.receipt['native_repeat']['tables_changed'] and self.receipt['native_repeat']['catalog_equal'] and self.receipt['candidate_repeat']['catalog_equal']
        require(fixture.tree(self.source/'source')==self.entry['source'], 'frozen source changed')
        require(fixture.tree(self.target/'source')==self.target_entry['source'], 'frozen target changed')
        if self.donor is not None:
            folder,entry=self.donor
            require(fixture.tree(folder/'source')==entry['source'], 'frozen Role donor changed')
        self.record()

    def cleanup(self):
        for suffix, db in [('candidate',self.own_db),('native',self.native_db)]:
            if not db.created:
                continue
            try:
                self.custody(suffix+'-cleanup-custody',db,cleanup=True)
                if self.backend=='postgres':
                    require(self.pg(suffix+'-no-clients','postgres',f"SELECT count(*) FROM pg_stat_activity WHERE datname='{db.name}';",cleanup=True)=='0', 'owned PG still has clients; retained')
                    self.pg(suffix+'-drop','postgres',f'DROP DATABASE {db.name};',cleanup=True)
                else:
                    self.ms_helper(suffix+'-drop',db,'drop',cleanup=True)
                self.receipt['cleanup'][suffix]='dropped verified owned database'
            except Exception as error:
                self.receipt['cleanup'][suffix]=f'retained; {error}'
            self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend',choices=('mssql','postgres','all'),default='all')
    parser.add_argument('--profile',action='append',choices=fixture.PROFILES)
    parser.add_argument('--matrix',choices=('retained','membership','roles','common-forms','all'),default='retained')
    parser.add_argument('--controls',type=Path,help='immutable Role controls, required for roles')
    parser.add_argument('--case',action='append',choices=sorted(set(fixture.RETAINED_DESCRIPTORS)|set(fixture.REGISTRY_ONLY_CASES)|ROLE_CASES|set(COMMON_FORM_CASES)))
    parser.add_argument('--binary',type=Path)
    parser.add_argument('--binary-sha256')
    parser.add_argument('--native27',type=Path,required=True)
    parser.add_argument('--native85',type=Path,required=True)
    parser.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'))
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    parser.add_argument('--keep-stage-backup',action='store_true')
    args=parser.parse_args()
    if args.execute:
        parser.error('Legacy native SQL source capture is disabled. Use frozen native evidence and ibcmd-rs-only SQL replay.')
    require(os.name=='nt' and ROOT.resolve(strict=True).drive.upper()=='F:', 'expected F laboratory')
    backends=('mssql','postgres') if args.backend=='all' else (args.backend,)
    for helper, digest in SQL_HELPERS.items():
        if 'mssql' in backends:
            require(fixture.sha(ROOT/helper)==digest, 'MSSQL helper changed')
    for tool in (args.native27,args.native85):
        require(tool.resolve(strict=True).is_file(),'native tool missing')
    args.native27=args.native27.resolve(strict=True)
    args.native85=args.native85.resolve(strict=True)
    for profile,tool in zip(fixture.PROFILES,(args.native27,args.native85),strict=True):
        require(tool.name.lower()=='ibcmd.exe' and tool.parent.parent.name==profile, 'native executable is not bound to the selected exact installation')
    if 'postgres' in backends:
        require(PG.is_file() and PG_ROOT.is_dir() and PG_ROOT.resolve().is_relative_to(ROOT.resolve()), 'owned PG cluster files absent or outside F')
    if 'mssql' in backends:
        require(args.sqlcmd is not None and Path(args.sqlcmd).is_file() and PS.is_file() and (ROOT/'sql').resolve(strict=True).is_relative_to(ROOT.resolve()), 'MSSQL administrative tools or owned F directory absent')
        args.sqlcmd=Path(args.sqlcmd).resolve(strict=True)
    if args.matrix=='roles':
        require(args.controls is not None,'Role matrix requires --controls')
        cohort=fixture.role_cohort_plans(ROOT,args.controls,valid_first=True)
        selected=ROLE_CASES
    elif args.matrix=='common-forms':
        selected=set(COMMON_FORM_CASES)
        cohort=[]
        executables=dict(zip(fixture.PROFILES,(args.native27,args.native85),strict=True))
        for profile, mode, folder, entry in common_form.frozen_controls(ROOT):
            require(fixture.sha(executables[profile])==entry['native_sha256'],'CommonForm native reference executable differs')
            cohort.extend((profile,case,folder,folder,entry,entry,None) for case,(selected_mode,_) in COMMON_FORM_CASES.items() if mode==selected_mode)
    else:
        selected=set(fixture.RETAINED_DESCRIPTORS if args.matrix!='membership' else ())
        if args.matrix!='retained': selected.update(fixture.REGISTRY_ONLY_CASES)
        cohort=fixture.registry_cohort_plans(ROOT)
    plans=[p for p in cohort if p[1] in selected and (not args.profile or p[0] in args.profile) and (not args.case or p[1] in args.case)]
    require(plans and (not args.case or set(args.case)<={p[1] for p in plans}), 'no matching frozen cases')
    count=len(plans)*len(backends)
    kept=count*24*MIB+(len(plans)*64*MIB if args.keep_stage_backup and 'mssql' in backends else 0)
    peak=2*GIB+512*MIB+kept
    free=shutil.disk_usage(ROOT).free
    print(json.dumps({'cases':count,'free_bytes':free,'reserve_bytes':RESERVE,'estimated_peak_bytes':peak,'eligible':free>=RESERVE+peak},indent=2))
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and free>=RESERVE+peak, 'explicit disposable target confirmation and SQL disk reserve required')
    require(args.binary and args.binary_sha256 and fixture.sha(args.binary)==args.binary_sha256.lower(), 'sealed candidate hash required')
    args.binary=args.binary.resolve(strict=True)
    info=json.loads(subprocess.check_output([str(args.binary),'build-info'],timeout=30))
    require(info.get('commit') and info.get('dirty') is False, 'candidate is not a sealed clean build')
    root=ROOT/('native-retained-registry-sql-'+uuid.uuid4().hex)
    root.mkdir()
    summary={'build_info':info,'binary_sha256':args.binary_sha256,'cases':[],'planned':count}
    save(root/'manifest.json',summary)
    for profile in fixture.PROFILES:
        if not any(p[0]==profile for p in plans): continue
        with tempfile.TemporaryDirectory(prefix='native-cache-',dir=root) as cache:
            for backend in backends:
                for p,case,source,target,entry,target_entry,donor in plans:
                    if p!=profile: continue
                    job=Case(args,root,Path(cache),backend,profile,case,source,entry,target,target_entry,donor)
                    try:
                        job.run_case()
                    except Exception as error:
                        job.receipt['error']=str(error)
                        job.receipt['strict_pass']=False
                        job.record()
                    finally:
                        job.cleanup()
                    summary['cases'].append({'backend':backend,'profile':profile,'case':case,'receipt_sha256':fixture.sha(job.run/'manifest.json'),'native_reference_complete':job.receipt.get('native_reference_complete',False),'candidate_apply_exit':job.receipt.get('candidate_apply_exit'),'stable_roundtrip':job.receipt.get('stable_roundtrip',False),'form_logical_pass':job.receipt.get('form_logical_pass',False),'refusal_preserved_stage':job.receipt.get('refusal_preserved_stage'),'strict_pass':job.receipt.get('strict_pass',False),'cleanup':job.receipt['cleanup']})
                    save(root/'manifest.json',summary)
    summary['complete']=True
    save(root/'manifest.json',summary)
    print('manifest',root/'manifest.json',fixture.sha(root/'manifest.json'))
    return 0 if all(c['strict_pass'] for c in summary['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
