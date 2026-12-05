"""Own-only Role publication with real synthetic assigned users.

Use the exact installed Enterprise runtime only to provision users through
the ordinary application API in a fresh, owned SQL database. Configuration
creation/import/apply/export never uses the platform. SQL equality checks
keep salted aggregate relation comparisons in memory; no user cells,
individual credential hashes or aggregate security digests enter receipts.
"""

import argparse
import importlib.util
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import time
import uuid


SPEC = importlib.util.spec_from_file_location('role_file', Path(__file__).with_name('own-retained-role-display-file.py'))
FILE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(FILE)
RUNTIME_SPEC = importlib.util.spec_from_file_location('role_runtime', Path(__file__).with_name('own-role-runtime-permissions-file.py'))
RUNTIME = importlib.util.module_from_spec(RUNTIME_SPEC)
RUNTIME_SPEC.loader.exec_module(RUNTIME)
OWN, SQL, LAB = FILE.OWN, FILE.SQL, FILE.LAB
require = SQL.require
CLUSTERS = {'8.3.27.2214': (2545, 2541), '8.5.1.1529': (4545, 4541)}
SECURITY = {'v8users', 'v8userpwdplcs', 'v8usersmatkeys', '_usersworkhistory'}
OPTIONAL_RIGHTS = {'rights-remove', 'rights-add'}
PERMISSION_EDITS = OPTIONAL_RIGHTS | {'rights-revoke'}


def fields(output):
    """Parse rac's documented label/value blocks without retaining output."""
    return [dict((key.strip(), value.strip()) for line in block.splitlines()
                 for key, sep, value in [line.partition(':')] if sep)
            for block in re.split(r'\r?\n\s*\r?\n', output.strip()) if block.strip()]


def startup():
    info = subprocess.STARTUPINFO()
    info.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    info.wShowWindow = subprocess.SW_HIDE
    return info


class Case(OWN.OwnCase):
    def __init__(self, args, root, backend, control):
        profile, mode, relative, digest = control
        self.frozen = (LAB / relative / '1Cv8.1CD').resolve(strict=True)
        self.frozen_sha = digest
        self.mode = mode
        self.registration = None
        self.registration_attempted = False
        # Created only for this synthetic infobase. Never recorded in a
        # receipt, source tree, environment variable or subprocess output.
        self.admin_secret = secrets.token_hex(24) + 'Az9!'
        self.viewer_secret = secrets.token_hex(24) + 'Az9!'
        self.runtime_attempted = False
        self.salt = uuid.uuid4().hex
        self.rac = Path(f'C:/Program Files/1cv8/{profile}/bin/rac.exe').resolve(strict=True)
        self.runtime = self.rac.with_name('1cv8.exe').resolve(strict=True)
        self.ras_port, self.agent_port = CLUSTERS[profile]
        self.cluster = None
        super().__init__(args, root, backend, (profile, 'assigned-role-' + mode, self.frozen.parent,
                                               self.frozen.parent, {'source': {}}, {'source': {}}, None))
        self.receipt.update(runtime_invocations=0, native_source_invocations=0,
                            frozen_file_sha256=digest, edit_kind=args.edit_kind,
                            runtime_observations=[])
        self.record()

    def rac_call(self, label, *args, accepted=(0,)):
        try:
            result = subprocess.run([str(self.rac), *args, f'localhost:{self.ras_port}'],
                                    env=self.env, cwd=self.temp, capture_output=True, timeout=60,
                                    creationflags=subprocess.CREATE_NO_WINDOW)
        except (subprocess.TimeoutExpired, OSError):
            raise RuntimeError(label + ' could not complete') from None
        step = {'label': label, 'exit': result.returncode}
        if result.returncode:
            raw = result.stderr + result.stdout
            decodings = [raw.decode(encoding, 'replace') for encoding in ('utf-8', 'cp866', 'cp1251')]
            diagnostic = '\n'.join(decodings).lower()
            categories = {
                'authentication': ('authentication', 'аутентификац', 'password', 'парол', 'access denied', 'доступ запрещ'),
                'connection': ('connection', 'соединени', 'подключени', 'network', 'сетев'),
                'database-format': ('dbms', 'database version', 'формат базы', 'верси', 'не поддерж', 'структур', 'несовмест'),
                'license': ('license', 'лицензи'),
                'argument': ('argument', 'option', 'параметр', 'аргумент'),
                'database-exists': ('already exists', 'существует'),
                'administration': ('admin', 'администратор', 'регистрац', 'registration'),
            }
            step['error_categories'] = [key for key, patterns in categories.items() if any(p in diagnostic for p in patterns)] or ['unclassified']
        self.receipt.setdefault('runtime_admin_steps', []).append(step)
        self.record()
        require(accepted is None or result.returncode in accepted, label + ' refused (no credentials requested or retried)')
        return result.returncode, result.stdout.decode('utf-8', 'replace')

    def locate(self, label):
        _, output = self.rac_call(label, 'infobase', 'summary', 'list', '--cluster=' + self.cluster)
        matches = [row for row in fields(output) if row.get('name') == self.own_db.name]
        require(len(matches) <= 1, 'ambiguous owned runtime registration')
        if not matches:
            return None
        return str(uuid.UUID(matches[0]['infobase']))

    def bind_cluster(self):
        _, output = self.rac_call('exact-cluster', 'cluster', 'list')
        entries = [row for row in fields(output) if row.get('port') == str(self.agent_port)]
        require(len(entries) == 1, 'exact configured runtime cluster unavailable')
        self.cluster = str(uuid.UUID(entries[0]['cluster']))

    def register_owned(self):
        self.bind_cluster()
        require(self.locate('registration-absent') is None, 'owned runtime name already registered')
        db = self.own_db
        dbms = 'MSSQLServer' if self.backend == 'mssql' else 'PostgreSQL'
        server = 'localhost' if self.backend == 'mssql' else '127.0.0.1:' + SQL.PG_PORT
        args = ['infobase', 'create', '--cluster=' + self.cluster, '--name=' + db.name,
                '--dbms=' + dbms, '--db-server=' + server, '--db-name=' + db.name, '--locale=en_US']
        if self.backend == 'postgres':
            args.append('--db-user=postgres')
        self.registration_attempted = True
        # Register only an existing, already initialized database. Never pass
        # --create-database, --clear-database or --drop-database.
        rc, _ = self.rac_call('register-existing-owned-database', *args, accepted=None)
        self.registration = self.locate('registered-identity')
        require(rc == 0 and self.registration is not None, 'runtime registration refused')
        _, output = self.rac_call('registration-target', 'infobase', 'info', '--cluster=' + self.cluster,
                                  '--infobase=' + self.registration)
        matches = [row for row in fields(output) if row.get('db-name') == db.name
                   and row.get('db-server') == server and row.get('dbms') == dbms]
        require(len(matches) == 1, 'runtime registration target differs')
        self.receipt['verified_registration'] = True
        self.record()

    def provision(self):
        self.register_owned()
        db = self.own_db
        log = self.temp / 'assigned-role-runtime.log'
        self.runtime_attempted = True
        parameter = ('Provision:' + self.admin_secret + ':' + self.viewer_secret
                     if self.args.edit_kind in PERMISSION_EDITS else self.admin_secret)
        try:
            result = subprocess.run([str(self.runtime), 'ENTERPRISE', '/S',
                                     f'localhost:{self.agent_port}\\{db.name}', '/DisableStartupMessages',
                                     '/DisableStartupDialogs', '/Out', str(log), '/C', parameter],
                                    env=self.env, cwd=self.temp, capture_output=True, timeout=150,
                                    startupinfo=startup(), creationflags=subprocess.CREATE_NO_WINDOW)
        except (subprocess.TimeoutExpired, OSError):
            raise RuntimeError('synthetic runtime did not complete') from None
        self.receipt['runtime_invocations'] += 1
        ok = (result.returncode == 0 and log.is_file()
              and log.read_bytes().decode('utf-8-sig', 'replace').strip() == 'AssignedRoleProbeOK')
        self.receipt['runtime_provisioning'] = {'exit': result.returncode, 'role_assignment_check': ok}
        self.record()
        require(ok, 'synthetic runtime user provisioning refused')
        self.unregister()

    def verify_viewer(self, label, expected):
        self.register_owned()
        db = self.own_db
        log = self.temp / (label + '-runtime.log')
        try:
            try:
                result = subprocess.run([str(self.runtime), 'ENTERPRISE', '/S',
                                         f'localhost:{self.agent_port}\\{db.name}', '/DisableStartupMessages',
                                         '/DisableStartupDialogs', '/Out', str(log), '/C', 'VerifyViewerRights',
                                         '/N', 'ProbeReader', '/P', self.viewer_secret], env=self.env, cwd=self.temp,
                                        capture_output=True, timeout=150, startupinfo=startup(),
                                        creationflags=subprocess.CREATE_NO_WINDOW)
            except (subprocess.TimeoutExpired, OSError):
                raise RuntimeError(label + ' synthetic viewer did not complete') from None
            self.receipt['runtime_invocations'] += 1
            observed = log.read_bytes().decode('utf-8-sig', 'replace').strip() if log.is_file() else ''
            marker = observed if observed in (RUNTIME.ALLOW_MARKER, RUNTIME.DENY_MARKER) else 'unexpected-or-missing'
            self.receipt['runtime_observations'].append({'label': label, 'exit': result.returncode,
                                                        'marker': marker, 'expected': expected,
                                                        'matches': result.returncode == 0 and marker == expected})
            self.record()
            require(marker == expected and result.returncode == 0, label + ' effective permission differs')
        finally:
            self.unregister()

    def unregister(self):
        if not self.registration_attempted:
            return
        found = self.locate('cleanup-registration-census')
        if found is None:
            self.registration_attempted = False
            return
        require(self.registration == found, 'runtime registration ownership not verified')
        # Let the ordinary client close before unregistering its test base.
        for index in range(15):
            _, output = self.rac_call(f'owned-runtime-sessions-{index}', 'session', 'list',
                                      '--cluster=' + self.cluster, '--infobase=' + found)
            active = [row for row in fields(output) if row.get('session')]
            if not active:
                break
            time.sleep(1)
        else:
            raise RuntimeError('owned runtime still has sessions; registration retained')
        auth = ['--infobase-user=ProbeAdministrator', '--infobase-pwd=' + self.admin_secret] if self.runtime_attempted else []
        self.rac_call('unregister-owned-runtime', 'infobase', 'drop', '--cluster=' + self.cluster,
                      '--infobase=' + found, *auth)
        require(self.locate('registration-absence-verified') is None, 'runtime registration remains')
        self.registration_attempted = False
        self.receipt['runtime_registration_removed'] = True
        self.record()

    def cleanup(self):
        try:
            self.unregister()
        except Exception as error:
            self.receipt['success'] = False
            self.receipt['cleanup']['registration'] = str(error).replace(self.admin_secret, '<redacted>')
            self.record()
            # Separately dispose of idle source copies; never inspect or
            # remove SQL files while runtime registration might remain.
            try:
                self.prune_scratch(retain_database=True)
            except Exception as cleanup_error:
                self.receipt['cleanup']['scratch_error'] = str(cleanup_error).replace(self.admin_secret, '<redacted>')
                self.record()
            return  # Never drop SQL while a possibly active runtime registration remains.
        super().cleanup()

    def private_query(self, statement):
        """Return only aggregate comparison values to memory; never log stdout."""
        db = self.own_db
        if self.backend == 'postgres':
            argv = [SQL.PG, '-w', '-h', '127.0.0.1', '-p', SQL.PG_PORT, '-U', 'postgres',
                    '-d', db.name, '-X', '-v', 'ON_ERROR_STOP=1', '-A', '-t', '-q', '-f', '-']
        else:
            argv = [self.args.sqlcmd, '-S', 'localhost', '-E', '-C', '-b', '-f', '65001',
                    '-d', db.name, '-h', '-1', '-W']
            statement = 'SET NOCOUNT ON; ' + statement + '\nGO\n'
        result = subprocess.run(list(map(str, argv)), input=statement.encode('utf-8'),
                                capture_output=True, cwd=self.temp, env=self.env, timeout=90,
                                creationflags=subprocess.CREATE_NO_WINDOW)
        require(result.returncode == 0, 'private aggregate SQL comparison refused')
        return result.stdout.decode('utf-8', 'strict').strip()

    def private_capture(self, label):
        self.custody(label + '-custody', self.own_db)
        pg = self.backend == 'postgres'
        if pg:
            names = self.private_query("SELECT relname FROM pg_class WHERE relnamespace='public'::regnamespace AND relkind='r' ORDER BY relname;").splitlines()
            catalog_sql = SQL.PG_CENSUS.split('\\gexec', 1)[1]
            catalog = sorted(self.private_query('BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;' + catalog_sql).splitlines())
        else:
            names = self.private_query("SELECT name FROM sys.tables WHERE schema_id=SCHEMA_ID('dbo') ORDER BY name;").splitlines()
            path = self.own_db.directory / (label + '-catalog.json')
            self.call(label + '-catalog', [SQL.PS, '-NoProfile', '-NonInteractive', '-File',
                      LAB / 'sql-additional-index-catalog.ps1', '-Database', self.own_db.name,
                      '-Directory', self.own_db.directory, '-Output', path], hash_only=True)
            catalog = SQL.canonical(SQL.read_json(path.read_text(encoding='utf-8-sig')))
        require(names and len(set(names)) == len(names) and all(re.fullmatch(r'[A-Za-z0-9_]+', n) for n in names), 'unexpected relation inventory')
        statements = []
        for name in names:
            if pg:
                statements.append(f'''SELECT '{name}|' || count(*)::text || '|' || encode(sha256(convert_to('{self.salt}' || coalesce(string_agg(row_to_json(t)::text,chr(10) ORDER BY row_to_json(t)::text COLLATE "C"),''),'UTF8')),'hex') FROM ONLY public."{name}" t;''')
            else:
                statements.append(f'''SELECT '{name}|' + CONVERT(varchar(20),COUNT_BIG(*)) + '|' + CONVERT(varchar(64), HASHBYTES('SHA2_256', CONVERT(varbinary(max), CONCAT(N'{self.salt}', CONVERT(nvarchar(max),(SELECT q.encoded AS [row] FROM (SELECT CONVERT(nvarchar(max),(SELECT t.* FOR XML RAW, BINARY BASE64, ELEMENTS XSINIL, TYPE)) AS encoded FROM dbo.[{name}] t) q ORDER BY q.encoded COLLATE Latin1_General_100_BIN2 FOR XML PATH(''), TYPE))))),2) FROM dbo.[{name}];''')
        result = self.private_query('\n'.join(statements))
        tables = {}
        for line in result.splitlines():
            name, count, digest = line.strip().split('|')
            require(name in names and name.lower() not in tables and re.fullmatch(r'[0-9a-fA-F]{64}', digest), 'invalid private comparison result')
            tables[name.lower()] = (int(count), digest)
        require(len(tables) == len(names) and SQL.SERVICE_TABLES <= tables.keys() and SECURITY <= tables.keys(), 'incomplete private relation census')
        # Persist only non-secret counts; digests never leave this object.
        self.receipt[label] = {'relation_count': len(tables), 'security_counts': {name: tables[name][0] for name in sorted(SECURITY)}}
        self.record()
        return catalog, tables

    def unchanged_nonservice(self, before, after):
        return before[0] == after[0] and {k: v for k, v in before[1].items() if k not in SQL.SERVICE_TABLES} == {k: v for k, v in after[1].items() if k not in SQL.SERVICE_TABLES}

    def run_case(self):
        require(SQL.fixture.sha(self.frozen) == self.frozen_sha, 'frozen File control differs')
        seed = self.run / 'seed-file'; seed.mkdir()
        copy = seed / '1Cv8.1CD'; shutil.copyfile(self.frozen, copy)
        baseline = self.run / 'baseline-source'
        self.call('own-export-file-seed', [self.args.binary, 'infobase', 'config', 'export',
                  '--db-path=' + str(seed), '--platform=' + self.profile, baseline], own=True)
        require(SQL.fixture.sha(copy) == self.frozen_sha == SQL.fixture.sha(self.frozen), 'File seed changed')
        # Pass a generated secret into the synthetic startup routine, not
        # into its source. The original immutable File fixture is untouched.
        app = baseline / 'Ext/ManagedApplicationModule.bsl'
        module = baseline / 'CommonModules/CovHandlers/Ext/Module.bsl'
        def change(path, replacements):
            data = path.read_bytes()
            for old, new in replacements:
                data = SQL.fixture.replace_bytes_once(data, old.encode('utf-8'), new.encode('utf-8'))
            path.write_bytes(data)
        optional = self.args.edit_kind in OPTIONAL_RIGHTS
        initially_absent = self.args.edit_kind == 'rights-add'
        rights = self.args.edit_kind in PERMISSION_EDITS
        allowed = RUNTIME.optional_catalog_probe(baseline) if optional else None
        if initially_absent:
            (baseline / FILE.RIGHTS).unlink()
        if rights:
            RUNTIME.write_generated_module(app, RUNTIME.APP)
            combined = (RUNTIME.optional_module() if optional else RUNTIME.MODULE).replace(
                'Функция ПроверитьНазначенияРолей(ПарольЧитателя) Экспорт',
                'Функция ПроверитьНазначенияРолей(ПараметрПаролей) Экспорт\n'
                '\tПароли = СтрРазделить(ПараметрПаролей, ":");\n'
                '\tЕсли Пароли.Количество() <> 2 Тогда\n'
                '\t\tВызватьИсключение "Unexpected fixture setup";\n'
                '\tКонецЕсли;\n\n'
                '\tПарольАдминистратора = Пароли[0];\n'
                '\tПарольЧитателя = Пароли[1];\n')
            combined = combined.replace('\tПарольАдминистратора = Строка(Новый УникальныйИдентификатор()) + "Az9!";\n', '')
            require('ПараметрПаролей' in combined and 'ПарольАдминистратора = Пароли[0]' in combined,
                    'synthetic runtime module shape differs')
            RUNTIME.write_generated_module(module, combined)
        else:
            change(app, [('CovHandlers.ПроверитьНазначенияРолей()',
                          'CovHandlers.ПроверитьНазначенияРолей(ПараметрЗапуска)')])
            change(module, [
            ('Функция ПроверитьНазначенияРолей() Экспорт',
             'Функция ПроверитьНазначенияРолей(ПарольАдминистратора) Экспорт'),
            ('СоздатьТестовогоПользователя("ProbeAdministrator", Метаданные.Роли.ProbeOperator);',
             'СоздатьТестовогоПользователя("ProbeAdministrator", Метаданные.Роли.ProbeOperator, ПарольАдминистратора);'),
            ('СоздатьТестовогоПользователя("ProbeReader", Метаданные.Роли.ProbeViewer);',
             'СоздатьТестовогоПользователя("ProbeReader", Метаданные.Роли.ProbeViewer,\r\n\t\tСтрока(Новый УникальныйИдентификатор()) + "Az9!");'),
            ('Процедура СоздатьТестовогоПользователя(Имя, Роль)',
             'Процедура СоздатьТестовогоПользователя(Имя, Роль, Пароль)'),
            ('Пользователь.Пароль = Строка(Новый УникальныйИдентификатор()) + "Az9!";',
             'Пользователь.Пароль = Пароль;'),
            ])
        db = self.own_db
        self.create(db)
        self.config('sql-create', db, 'create', '--create-database', '--locale=en_US')
        self.import_source('initial-import', baseline)
        self.config('initial-apply', db, 'config', 'apply', '--dynamic=disable', '--force')
        self.provision()
        if rights:
            self.verify_viewer('initial', RUNTIME.DENY_MARKER if initially_absent else RUNTIME.ALLOW_MARKER)
        original = self.run / 'original-export'; self.export('own-baseline-export', original)
        require(FILE.source(original) == FILE.source(baseline), 'own SQL baseline source differs')
        before = self.private_capture('assigned-baseline')
        require(before[1]['v8users'][0] >= 2, 'runtime did not create assigned users')
        edit = self.run / 'edited'; shutil.copytree(original, edit)
        role = edit / (FILE.RIGHTS if rights else FILE.ROLE)
        if optional:
            if initially_absent:
                role.parent.mkdir(parents=True, exist_ok=True)
                role.write_bytes(allowed)
            else:
                require(role.read_bytes() == allowed, 'optional Rights baseline differs')
                role.unlink()
        elif rights:
            allowed = role.read_bytes()
            role.write_bytes(FILE.revoke_synthetic_catalog_rights(allowed))
        else:
            allowed = role.read_bytes()
            role.write_bytes(SQL.fixture.replace_bytes_once(allowed, b'<Comment/>', b'<Comment>Retained role metadata control</Comment>'))
        self.receipt['directions'] = []
        prior = original
        for direction, selected in (('forward', edit), ('inverse', original)):
            before = self.private_capture(direction + '-before') if rights else before
            self.import_source(direction + '-import', selected)
            staged = self.private_capture(direction + '-staged')
            require(self.unchanged_nonservice(before, staged), 'source staging changed user/application state')
            result = self.config(direction + '-apply', db, 'config', 'apply', '--dynamic=disable', '--force', accepted=None)
            applied = self.private_capture(direction + '-applied')
            if result.returncode:
                require(staged == applied, 'refused Role apply changed the held database')
                raise RuntimeError(direction + ' Role apply refused; exact preimage preserved')
            require(self.unchanged_nonservice(before, applied) and applied[1]['configsave'][0] == 0,
                    'Role apply changed user/application data or retained stage')
            output = self.run / (direction + '-export'); self.export(direction + '-export', output)
            expected, actual = FILE.source(selected), FILE.source(output)
            if rights and not optional and direction == 'forward':
                canonical = FILE.expected_canonical_revocation(allowed)
                require((output / FILE.RIGHTS).read_bytes() == canonical and
                        {k: v for k, v in expected.items() if k != FILE.RIGHTS} ==
                        {k: v for k, v in actual.items() if k != FILE.RIGHTS}, 'canonical retained Rights differs')
            else:
                require(expected == actual, 'Role source roundtrip differs')
            target_absent = (not initially_absent) if direction == 'forward' else initially_absent
            if optional:
                metadata = FILE.optional_rights_metadata_replay(prior, output, self.profile, added=not target_absent)
            else:
                metadata = FILE.metadata_replay(prior, output, self.profile,
                                                'Role.ProbeViewer.Rights' if rights else 'Role.ProbeViewer')
            self.config(direction + '-repeat', db, 'config', 'apply', '--dynamic=disable', '--force')
            require(applied == self.private_capture(direction + '-repeated'), 'no-stage repeat changed database')
            if rights:
                self.verify_viewer(direction, RUNTIME.DENY_MARKER if target_absent else RUNTIME.ALLOW_MARKER)
            self.receipt['directions'].append({'direction': direction, 'source_exact': True,
                'metadata': metadata, 'nonservice_exact': True, 'repeat_exact': True})
            self.record()
            prior = output
        require(SQL.fixture.sha(self.frozen) == self.frozen_sha, 'immutable File control changed')
        self.receipt['success'] = True
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--backend', choices=('mssql', 'postgres', 'all'), default='all')
    parser.add_argument('--profile', action='append', choices=tuple(CLUSTERS))
    parser.add_argument('--mode', action='append', choices=('isolated', 'distributed'))
    parser.add_argument('--edit-kind', choices=('description', 'rights-revoke', 'rights-remove', 'rights-add'), default='description')
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    if args.edit_kind in OPTIONAL_RIGHTS:
        require(not args.mode or args.mode == ['isolated'], 'optional Rights controls require isolated synthetic bases')
        args.mode = ['isolated']
    require(__debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'owned Windows F lab required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name == 'ibcmd-rs.exe' and SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'sealed candidate required')
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], env=env, timeout=30))
    require(build.get('package') == 'ibcmd-rs' and build.get('commit') == args.commit and build.get('dirty') is False, 'wrong clean candidate')
    args.native27 = args.native85 = args.binary
    backends = ('mssql', 'postgres') if args.backend == 'all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file(), 'MSSQL tools unavailable')
        args.sqlcmd = args.sqlcmd.resolve(strict=True)
        for name, digest in SQL.SQL_HELPERS.items():
            require(SQL.fixture.sha(LAB / name) == digest, 'SQL helper changed')
    else:
        args.sqlcmd = None
    if 'postgres' in backends:
        require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PG unavailable')
    controls = [c for c in FILE.CONTROLS if (not args.profile or c[0] in args.profile) and (not args.mode or c[1] in args.mode)]
    require(controls, 'no selected assigned-user controls')
    for profile, _, relative, digest in controls:
        original = (LAB / relative / '1Cv8.1CD').resolve(strict=True)
        require(original.is_relative_to(LAB.resolve(strict=True)) and SQL.fixture.sha(original) == digest, 'frozen assigned-user control differs')
    eligible = shutil.disk_usage(LAB).free >= SQL.RESERVE + 3 * SQL.GIB
    print(json.dumps({'cases': len(controls) * len(backends), 'native_source_invocations': 0, 'eligible': eligible}), flush=True)
    if not args.execute:
        return 0
    require(eligible and args.confirm_owned_targets, 'owned disposable confirmation and disk reserve required')
    root = LAB / ('own-assigned-role-sql-' + uuid.uuid4().hex); root.mkdir(); print(root, flush=True)
    index = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'runner_sha256': SQL.fixture.sha(Path(__file__)),
             'native_source_invocations': 0, 'cases': [], 'complete': False}
    SQL.save(root / 'manifest.json', index)
    for control in controls:
        for backend in backends:
            case = Case(args, root, backend, control)
            try:
                case.run_case()
            except Exception as error:
                case.receipt.update(success=False, error=str(error).replace(case.admin_secret, '<redacted>').replace(case.viewer_secret, '<redacted>')); case.record()
            finally:
                case.cleanup()
            entry = {'profile': control[0], 'mode': control[1], 'backend': backend,
                     'success': case.receipt.get('success', False), 'error': case.receipt.get('error'),
                     'cleanup': case.receipt['cleanup'], 'manifest_sha256': SQL.fixture.sha(case.run / 'manifest.json')}
            index['cases'].append(entry); SQL.save(root / 'manifest.json', index)
            print(control[0], control[1], backend, entry['success'], entry['error'], flush=True)
            if not OWN.cleanup_complete(case.receipt):
                index['stopped_reason'] = 'previous owned cleanup not confirmed; no further cases started'
                SQL.save(root / 'manifest.json', index)
                print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
                return 1
    index['complete'] = True; SQL.save(root / 'manifest.json', index)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in index['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
