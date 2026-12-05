"""Own-only populated direct-reference additions to every primary Ref family.

Uses compact public Coverage descriptors, real SQL rows, complete unrelated
catalog/data comparison, source identities and XDTO properties. Every owned
database, backup and copied tree is cleaned before the next case.
"""
import argparse
import base64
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
SPEC = importlib.util.spec_from_file_location('ref_custody', Path(__file__).with_name('own-enum-order-sql.py'))
PG = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PG)
OWN, SQL, LAB, HELPER = PG.OWN, PG.SQL, PG.LAB, PG.HELPER
REPO, PROFILES = PG.REPO, PG.PROFILES
require, write_tree, source_tree = PG.require, PG.write_tree, PG.source_tree
HOST = 'Catalogs/CovTemplate.xml'
TARGETS = (
    ('Catalog', 'Catalogs', 'CovTemplate', 'Reference'),
    ('Document', 'Documents', 'CovTemplate', 'Document'),
    ('Enum', 'Enums', 'CovTemplate', 'Enum'),
    ('ChartOfCharacteristicTypes', 'ChartsOfCharacteristicTypes', 'CovTemplate', 'Chrc'),
    ('ChartOfAccounts', 'ChartsOfAccounts', 'CovTemplate', 'Acc'),
    ('ChartOfCalculationTypes', 'ChartsOfCalculationTypes', 'CovTemplate', 'CKinds'),
    ('BusinessProcess', 'BusinessProcesses', 'CovTemplate', 'BPr'),
    ('Task', 'Tasks', 'CovTask', 'Task'),
    ('ExchangePlan', 'ExchangePlans', 'CovTemplate', 'Node'),
)
ATTRIBUTES = {kind: ('Ref' + kind, uuid.UUID(int=0x87501000 + index))
              for index, (kind, _, _, _) in enumerate(TARGETS)}


def initial_source(profile):
    tree = PG.initial_source(profile)
    public = REPO / f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native'
    members = []
    for (kind, folder, name, _) in TARGETS:
        path = f'{folder}/{name}.xml'
        if path not in tree:
            tree[path] = (public / path).read_bytes()
            members.append(f'<{kind}>{name}</{kind}>')
    tree['Configuration.xml'] = HELPER.replace(tree['Configuration.xml'], '</ChildObjects>',
                                                ''.join(members) + '</ChildObjects>', 'reference target members')
    return tree


def metadata_id(tree, kind, path):
    pattern = rb'<' + kind.encode('ascii') + rb' uuid="([0-9a-f-]{36})">'
    matches = re.findall(pattern, tree[path])
    require(len(matches) == 1, 'missing exact fixture descriptor identity')
    return uuid.UUID(matches[0].decode('ascii'))


def edit_source(profile, tree):
    public = REPO / f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native'
    donor = (public / 'Catalogs/CovBindingProducts.xml').read_bytes()
    matches = re.findall(rb'<Attribute uuid="70c725c6-f28c-5078-aa6a-9abe0eac6aae">.*?</Attribute>', donor, re.S)
    require(len(matches) == 1, 'public attribute donor differs')
    host = tree[HOST]
    eol = b'\r\n' if b'\r\n' in host else b'\n'
    block = matches[0].replace(b'\r\n', b'\n').replace(b'\n', eol)
    attributes = []
    for kind, _, target, _ in TARGETS:
        name, identity = ATTRIBUTES[kind]
        item = HELPER.replace(block, '70c725c6-f28c-5078-aa6a-9abe0eac6aae', str(identity), 'attribute UUID')
        item = HELPER.replace(item, '<Name>UnitOfMeasure</Name>', f'<Name>{name}</Name>', 'attribute name')
        item = HELPER.replace(item, 'cfg:CatalogRef.CovBindingUnits', f'cfg:{kind}Ref.{target}', 'attribute type')
        attributes.append(b'\t\t\t' + item)
    result = dict(tree)
    require(host.count(b'<ChildObjects/>') == 1, 'host already has metadata children')
    result[HOST] = host.replace(b'<ChildObjects/>', b'<ChildObjects>' + eol + eol.join(attributes) + eol + b'\t\t</ChildObjects>')
    return result


def relation(snapshot, name):
    matches = [actual for actual in snapshot['tables'] if actual.lower() == name.lower()]
    require(len(matches) == 1, 'relation is absent or ambiguous')
    return matches[0]


def rows(snapshot, table):
    return [{key.lower(): value for key, value in row.items()} for row in snapshot['tables'][table]]


def catalog_for(catalog, table, selected):
    result = {}
    for kind, entries in catalog.items():
        require(isinstance(entries, list), 'unknown catalog census')
        result[kind] = [entry for entry in entries
                        if (str(entry.get('table', entry.get('table_name', entry.get('tablename', '')))).lower() == table.lower()) == selected]
    return result


def xdto_properties(snapshot):
    wire = SQL.param_plain(snapshot, PG.XDTO).decode('utf-8-sig')
    prefix, suffix = '{2,1,\r\n{\r\n{#base64:', '}\r\n}\r\n}'
    require(wire.startswith(prefix) and wire.endswith(suffix), 'unexpected XDTO envelope')
    xml = ET.fromstring(base64.b64decode(wire[len(prefix):-len(suffix)].replace('\r\r\n', ''), validate=True))
    ns = '{http://v8.1c.ru/8.1/xdto}'
    definitions = [element for element in xml.iter(ns + 'objectType') if element.get('name') == 'CatalogObject.CovTemplate']
    require(len(definitions) == 1, 'host XDTO definition differs')
    return {element.get('name'): element.attrib for element in definitions[0].findall(ns + 'property')}


def allocation_rows(snapshot):
    ledger = SQL.param_plain(snapshot, 'dbnames').decode('utf-8-sig')
    entries = [(str(uuid.UUID(identity)), kind, int(number)) for identity, kind, number in
               re.findall(r'\{\s*([0-9a-f-]{36})\s*,\s*"([^"]+)"\s*,\s*([0-9]+)\s*\}', ledger, re.I)]
    head = re.match(r'\{\s*([0-9]+),\s*\{\s*([0-9]+),', ledger)
    require(head and int(head[2]) == len(entries), 'DBNames census differs')
    maximum = int(head[1])
    occupied = {number for _, _, number in entries}
    require(len(occupied) == len(entries) and 0 < maximum <= 4096 and all(0 < n <= maximum for n in occupied),
            'invalid synthetic DBNames census')
    return maximum, entries, sorted(set(range(1, maximum+1))-occupied)


class Case(PG.Case):
    def seed(self, table):
        db = self.own_db
        require(re.fullmatch(r'_reference[0-9]+', table, re.I), 'unbound synthetic Catalog relation')
        self.custody('seed-custody', db)
        if self.backend == 'mssql':
            self.ms('seed', f"SET NOCOUNT ON; INSERT INTO [{db.name}].dbo.[{table}] (_IDRRef,_Marked,_Code,_Description,_PredefinedID) VALUES(CONVERT(binary(16),1),0x00,N'A',N'Alpha',CONVERT(binary(16),0)),(CONVERT(binary(16),2),0x00,N'B',N'Beta',CONVERT(binary(16),0));")
        else:
            self.pg('seed', db.name, f"INSERT INTO public.\"{table}\" (_idrref,_version,_marked,_code,_description,_predefinedid) VALUES(decode(repeat('01',16),'hex'),17,false,'A'::public.mvarchar(9),'Alpha'::public.mvarchar(25),decode(repeat('00',16),'hex')),(decode(repeat('02',16),'hex'),19,false,'B'::public.mvarchar(9),'Beta'::public.mvarchar(25),decode(repeat('00',16),'hex'));")

    def structural_apply(self, label, preimage, backup=None):
        options = ['--recovery-backup=' + str(backup)] if backup else []
        result = self.config(label, self.own_db, 'config', 'apply', '--dynamic=disable', '--force', *options, accepted=None)
        if result.returncode:
            self.exact(label + '-refused-unchanged', preimage, self.capture(label + '-refused'))
            if self.backend == 'mssql':
                self.custody(label + '-plan-custody', self.own_db)
                diagnostic = self.call(label + '-plan', [self.args.binary, 'mssql-restructure',
                    '--database', self.own_db.name, '--dry-run'], own=True, accepted=None)
                self.receipt['plan_diagnostic'] = {'exit': diagnostic.returncode,
                    'stderr': diagnostic.stderr.decode('utf8', 'replace')[:4000]}
                self.record()
            raise RuntimeError(label + ' refused; exact staged preimage preserved')

    def primary_index(self, label, table):
        require(self.backend == 'postgres' and re.fullmatch(r'_reference[0-9]+', table), 'unbound primary key query')
        self.custody(label + '-custody', self.own_db)
        result = json.loads(self.pg(label, self.own_db.name,
            "SELECT coalesce(json_agg(json_build_object('constraint',c.conname,'index',k.relname,"
            "'definition',pg_get_constraintdef(c.oid),'valid',c.convalidated AND i.indisvalid AND i.indisready,"
            "'primary',i.indisprimary,'unique',i.indisunique)),'[]'::json) FROM pg_constraint c "
            "JOIN pg_class k ON k.oid=c.conindid JOIN pg_index i ON i.indexrelid=k.oid "
            f"WHERE c.conrelid='public.{table}'::regclass AND c.contype='p';"))
        require(len(result) == 1, 'host must have exactly one primary constraint')
        fact = result[0]
        require(fact['definition'] == 'PRIMARY KEY (_idrref)' and fact['valid'] and fact['primary'] and fact['unique'],
                'host primary constraint differs')
        require(fact['constraint'] == fact['index'] and re.fullmatch(table + r'(?:ng)?_pkey[0-9]*', fact['index']),
                'unexpected generated primary index identity')
        self.receipt[label] = fact
        self.record()
        return fact['index']

    def check_published(self, before, after, table, primary_before=None):
        require(SQL.stage_empty(after), 'publication retained ConfigSave')
        changed = SQL.differences(before, after)
        permitted = {table.lower(), 'dbschema', 'schemastorage'}
        require({name.lower() for name in changed['nonservice_tables_changed']} <= permitted,
                'unrelated nonservice relation changed')
        require(catalog_for(before['catalog'], table, False) == catalog_for(after['catalog'], table, False),
                'unrelated physical catalog changed')
        old = sorted(rows(before, table), key=lambda row: row['_code'])
        current = sorted(rows(after, table), key=lambda row: row['_code'])
        require(len(old) == len(current) == 2, 'seeded host row census differs')
        additions = {'_fld' + str(PG.allocation(after, identity, 'Fld')) + 'rref' for _, identity in ATTRIBUTES.values()}
        require(len(additions) == len(ATTRIBUTES), 'aliased reference column allocation')
        old_max, old_entries, old_holes = allocation_rows(before)
        new_max, new_entries, _ = allocation_rows(after)
        expected_numbers = ((old_holes if self.profile == '8.5.1.1529' else []) +
                            list(range(old_max+1, old_max+1+len(ATTRIBUTES))))[:len(ATTRIBUTES)]
        expected_entries = [(str(identity), 'Fld', number) for (_, identity), number in zip(ATTRIBUTES.values(), expected_numbers, strict=True)]
        require(set(new_entries) == set(old_entries) | set(expected_entries) and new_max == max(old_max, *expected_numbers),
                'exact allocation policy or retained ledger differs')
        self.receipt['reference_allocation'] = {'numbers': expected_numbers, 'before_max': old_max, 'after_max': new_max,
                                                'retained_entries_exact': True}
        self.record()
        empty = ({'binary': base64.b64encode(bytes(16)).decode('ascii')} if self.backend == 'mssql' else '\\x' + '00' * 16)
        for previous, next_row in zip(old, current, strict=True):
            require(set(next_row) == set(previous) | additions, 'host physical columns differ')
            require(all(next_row[k] == v for k,v in previous.items() if k != '_version'), 'mapped host data changed')
            require(all(next_row[k] == empty for k in additions), 'new reference default differs')
            require(next_row['_version'] != previous['_version'] if self.backend == 'mssql' else next_row['_version'] == 0,
                    'backend rowversion policy differs')
        old_def = catalog_for(before['catalog'], table, True)
        next_def = catalog_for(after['catalog'], table, True)
        column_key = 'column' if self.backend == 'mssql' else 'column_name'
        require([column for column in next_def['columns'] if column[column_key].lower() not in additions] == old_def['columns'], 'existing host columns differ')
        for column in next_def['columns']:
            if column[column_key].lower() in additions:
                require((column['type'].lower() == 'binary' and column['max_length'] == 16 and not column['nullable']) if self.backend == 'mssql'
                        else (column['is_nullable'] == 'NO' and column['udt_name'] == 'bytea'), 'reference physical column type differs')
        primary_after = self.primary_index('edited-primary', table) if self.backend == 'postgres' else None
        def index_semantics(entries, primary):
            if self.backend == 'postgres':
                primary_entries = [entry for entry in entries if entry['indexname'] == primary]
                require(len(primary_entries) == 1, 'primary index missing from physical census')
                entry = primary_entries[0]
                require(entry['indexdef'] == f'CREATE UNIQUE INDEX {primary} ON public.{table} USING btree (_idrref)',
                        'primary index physical definition differs')
                # Only the server's generated PK name may change during a
                # generation swap. The live constraint above binds its exact
                # role; every secondary index (including its name) is exact.
                return sorted(SQL.canonical(entry) for entry in entries if entry['indexname'] != primary)
            # SQL Server generates the physical primary-constraint name
            # when the host is rebuilt. Compare all other index facts.
            return sorted(SQL.canonical({key: value for key, value in entry.items()
                                         if key != 'id' and not (entry.get('primary') and key == 'name')})
                          for entry in entries)
        if index_semantics(old_def['indexes'], primary_before) != index_semantics(next_def['indexes'], primary_after):
            self.receipt['index_difference'] = {'before': old_def['indexes'], 'after': next_def['indexes']}
            self.record()
            raise RuntimeError('host indexes differ')
        properties = xdto_properties(after)
        for kind, _, target, _ in TARGETS:
            name, _ = ATTRIBUTES[kind]
            prop = properties.get(name, {})
            require(prop.get('type','').split(':')[-1] == f'{kind}Ref.{target}' and 'lowerBound' not in prop,
                    'XDTO target property differs')
        self.receipt['publication'] = {'converted_rows': len(current), 'new_reference_columns': len(additions),
                                       'unrelated_catalog_and_rows_exact': True, 'xdto_exact': True}
        self.record()

    def restore_backup(self, backup, *, prefix='restore'):
        db = self.own_db
        self.custody(prefix+'-custody', db)
        require(backup.resolve(strict=True).parent == db.directory.resolve(strict=True) and backup.stat().st_size > 0, 'unowned backup')
        OWN.path_identity(backup)
        escaped = str(backup).replace("'", "''")
        # Bind the newly created backup to exactly the owned database and
        # both of its verified physical files before replacing the test DB.
        files = self.ms(prefix+'-backup-file-identities', f"SET NOCOUNT ON; SELECT b.physical_name FROM msdb.dbo.backupset s JOIN msdb.dbo.backupmediafamily m ON m.media_set_id=s.media_set_id JOIN msdb.dbo.backupfile b ON b.backup_set_id=s.backup_set_id WHERE s.database_name=N'{db.name}' AND m.physical_device_name=N'{escaped}' AND b.file_type IN('D','L') ORDER BY b.file_type;").splitlines()
        require({os.path.normcase(str(Path(name.strip()).resolve())) for name in files} ==
                {os.path.normcase(str((db.directory/name).resolve())) for name in ('data.mdf','log.ldf')} and len(files)==2,
                'backup does not bind the exact owned files')
        self.ms(prefix+'-verify-backup', f"RESTORE VERIFYONLY FROM DISK=N'{escaped}';")
        require(self.ms(prefix+'-no-clients', f"SET NOCOUNT ON; SELECT COUNT_BIG(*) FROM sys.dm_exec_sessions WHERE is_user_process=1 AND database_id=DB_ID(N'{db.name}');") == '0', 'owned database has active sessions')
        self.ms(prefix, f"RESTORE DATABASE [{db.name}] FROM DISK=N'{escaped}' WITH REPLACE, RECOVERY;")

    def run_case(self):
        db = self.own_db
        authored = self.run / 'initial-source'
        write_tree(authored, initial_source(self.profile))
        self.create(db)
        self.config('create', db, 'create', '--create-database', '--locale=en_US')
        self.import_source('initial-import', authored)
        self.apply('initial-apply', self.capture('initial-staged'))
        initial = self.capture('initial-applied')
        original_dir = self.run / 'baseline-export'
        self.export('baseline-export', original_dir)
        original = source_tree(original_dir)
        table = relation(initial, '_Reference' + str(PG.allocation(initial, metadata_id(original,'Catalog',HOST), 'Reference')))
        self.seed(table)
        before = self.capture('populated-before')
        max_name, entries, holes = allocation_rows(before)
        self.receipt['initial_allocation_census'] = {
            'max': max_name, 'holes': holes,
            'application': [{ 'kind': kind, 'number': number, 'id': identity }
                            for identity,kind,number in entries if uuid.UUID(identity).int],
            'system_tail': [{ 'kind': kind, 'number': number }
                            for identity,kind,number in entries if not uuid.UUID(identity).int and number>=min(n for i,_,n in entries if uuid.UUID(i).int)],
            'relations': sorted(before['tables']),
        }
        self.record()
        primary_before = self.primary_index('original-primary', table) if self.backend == 'postgres' else None
        edited = edit_source(self.profile, original)
        updated_dir = self.run / 'updated-source'
        write_tree(updated_dir, edited)
        self.import_source('edit-import', updated_dir)
        stage = self.capture('edit-staged')
        self.stage_change('only-stage', before, stage)
        backup = db.directory / 'preimage.bak' if self.backend == 'mssql' else None
        artifact_root = self.run / 'candidate-data/config-apply-recovery'
        prior = set(artifact_root.iterdir()) if artifact_root.is_dir() else set()
        self.structural_apply('edit-apply', stage, backup)
        artifact = None
        if not backup:
            new = set(artifact_root.iterdir()) - prior
            require(len(new)==1, 'missing sole recovery artifact')
            artifact = next(iter(new))
        after = self.capture('edited-applied')
        self.check_published(before, after, table, primary_before)
        for kind, folder, name, allocation_kind in TARGETS:
            identity = metadata_id(original, kind, f'{folder}/{name}.xml')
            number = PG.allocation(before, identity, allocation_kind)
            require(PG.allocation(after, identity, allocation_kind) == number, 'retained target DBNames allocation changed')
            relation(after, '_' + allocation_kind + str(number))
        output = self.run / 'edited-export'
        self.export('export-edited', output)
        require(source_tree(output) == edited, 'edited canonical source differs')
        old_ids, _ = OWN.dump_info((original_dir/'ConfigDumpInfo.xml').read_bytes(), self.profile)
        new_ids, _ = OWN.dump_info((output/'ConfigDumpInfo.xml').read_bytes(), self.profile)
        require(all(new_ids.get(name)==value for name,value in old_ids.items()), 'retained metadata identity changed')
        require(set(new_ids)-set(old_ids) == {'Catalog.CovTemplate.Attribute.'+name for name,_ in ATTRIBUTES.values()}, 'new metadata census differs')
        for name, identity in ATTRIBUTES.values():
            require(new_ids['Catalog.CovTemplate.Attribute.'+name][0] == str(identity), 'new attribute UUID differs')
        self.apply('repeat', after)
        self.exact('repeat-exact', after, self.capture('repeated'))
        if backup:
            self.restore_backup(backup)
        else:
            self.recover('restore-generation', artifact)
        self.exact('recovered-stage', stage, self.capture('recovered'))
        self.receipt.update(success=True, native_invocations=0, reference_families=len(TARGETS),
                            exact_source=True, exact_recovery=True)
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--backend', choices=('mssql','postgres','all'), default='all')
    parser.add_argument('--profile', action='append', choices=PROFILES)
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:', 'owned F laboratory required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(), 'sealed binary differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build identity differs')
    pin=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pin)==4 and pin[:2]==['160000','commit'] and subprocess.check_output(['git','-C',str(REPO/'tests/fixtures/1c-fixtures'),'rev-parse','HEAD'],text=True,timeout=30).strip()==pin[2], 'fixture checkout differs')
    backends=('mssql','postgres') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file(),'MSSQL custody tools unavailable')
        args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items():
            require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    else:
        args.sqlcmd=None
    if 'postgres' in backends:
        require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PG unavailable')
    args.native27=args.native85=args.binary
    profiles=args.profile or PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    plans={profile:HELPER.hashes(initial_source(profile)) for profile in profiles}
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+3*SQL.GIB
    print(json.dumps({'cases':len(profiles)*len(backends),'families':len(TARGETS),'native_invocations':0,'eligible':eligible}),flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-retained-reference-sql-'+uuid.uuid4().hex);root.mkdir();print(root,flush=True)
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),'fixture_commit':pin[2],'native_invocations':0,'complete':False,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        for backend in backends:
            case=Case(args,root,backend,(profile,'retained-reference',REPO,REPO,{'source':plans[profile]},{'source':plans[profile]},None))
            try: case.run_case()
            except Exception as error: case.receipt.update(success=False,error=str(error));case.record()
            finally: case.cleanup()
            manifest['cases'].append({'profile':profile,'backend':backend,'success':case.receipt.get('success',False),'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],'receipt_sha256':HELPER.sha(case.run/'manifest.json')})
            SQL.save(root/'manifest.json',manifest)
            if not OWN.cleanup_complete(case.receipt):
                print('cleanup not verified; stopping cases',root/'manifest.json',flush=True);return 1
    manifest['complete']=True;SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
