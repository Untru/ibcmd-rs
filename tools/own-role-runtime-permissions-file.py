"""Observe actual viewer permission decisions in fresh owned File databases.

Only ibcmd-rs creates and publishes configuration sources. For an independent
behavior check, the exact Enterprise application runtime provisions new
synthetic principals through its public API and authenticates the newly
created viewer normally. No existing account, credential, or security store
is read or changed. The disposable test password is never logged or saved.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import uuid


SPEC = importlib.util.spec_from_file_location('role_display_file', Path(__file__).with_name('own-retained-role-display-file.py'))
FILE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(FILE)
OWN, SQL, LAB = FILE.OWN, FILE.SQL, FILE.LAB
ADMIN_MARKER = 'AssignedRoleProbeOK'
ALLOW_MARKER = 'RoleProbeRightsAllowed'
DENY_MARKER = 'RoleProbeRightsDenied'

# These are generated clean-room application modules for the disposable
# control, not application code extracted from a user's configuration.
APP = '''Процедура ПриНачалеРаботыСистемы()
	Попытка
		Если ПараметрЗапуска = "VerifyViewerRights" Тогда
			Сообщить(CovHandlers.ПроверитьПраваЧитателя());
		ИначеЕсли Лев(ПараметрЗапуска, 10) = "Provision:" Тогда
			Сообщить(CovHandlers.ПроверитьНазначенияРолей(Сред(ПараметрЗапуска, 11)));
		Иначе
			Сообщить("RoleProbeFailed");
		КонецЕсли;
	Исключение
		Сообщить("RoleProbeFailed");
	КонецПопытки;
	ЗавершитьРаботуСистемы(Ложь);
КонецПроцедуры'''

MODULE = '''Функция ПроверитьНазначенияРолей(ПарольЧитателя) Экспорт
	Если ПустаяСтрока(ПарольЧитателя)
		Или ПользователиИнформационнойБазы.НайтиПоИмени("ProbeAdministrator") <> Неопределено
		Или ПользователиИнформационнойБазы.НайтиПоИмени("ProbeReader") <> Неопределено Тогда
		ВызватьИсключение "Unexpected fixture setup";
	КонецЕсли;

	ПарольАдминистратора = Строка(Новый УникальныйИдентификатор()) + "Az9!";
	СоздатьТестовогоПользователя("ProbeAdministrator", Метаданные.Роли.ProbeOperator, ПарольАдминистратора);
	СоздатьТестовогоПользователя("ProbeReader", Метаданные.Роли.ProbeViewer, ПарольЧитателя);

	Администратор = ПользователиИнформационнойБазы.НайтиПоИмени("ProbeAdministrator");
	Читатель = ПользователиИнформационнойБазы.НайтиПоИмени("ProbeReader");
	Если Администратор.Роли.Содержит(Метаданные.Роли.ProbeOperator)
		И Не Администратор.Роли.Содержит(Метаданные.Роли.ProbeViewer)
		И Читатель.Роли.Содержит(Метаданные.Роли.ProbeViewer)
		И Не Читатель.Роли.Содержит(Метаданные.Роли.ProbeOperator) Тогда
		Возврат "AssignedRoleProbeOK";
	КонецЕсли;
	ВызватьИсключение "Unexpected fixture role census";
КонецФункции

Процедура СоздатьТестовогоПользователя(Имя, Роль, Пароль)
	Пользователь = ПользователиИнформационнойБазы.СоздатьПользователя();
	Пользователь.Имя = Имя;
	Пользователь.ПолноеИмя = Имя;
	Пользователь.АутентификацияСтандартная = Истина;
	Пользователь.Пароль = Пароль;
	Пользователь.Роли.Добавить(Роль);
	Пользователь.Записать();
КонецПроцедуры

Функция ПроверитьПраваЧитателя() Экспорт
	Если Не РольДоступна("ProbeViewer") Или РольДоступна("ProbeOperator") Тогда
		ВызватьИсключение "Unexpected authenticated viewer role";
	КонецЕсли;
	ЧтениеРазрешено = ПравоДоступа("Чтение", Метаданные.Справочники.CovTemplate);
	ПросмотрРазрешен = ПравоДоступа("Просмотр", Метаданные.Справочники.CovTemplate);
	Если ЧтениеРазрешено И ПросмотрРазрешен Тогда
		Возврат "RoleProbeRightsAllowed";
	КонецЕсли;
	Если Не ЧтениеРазрешено И Не ПросмотрРазрешен Тогда
		Возврат "RoleProbeRightsDenied";
	КонецЕсли;
	ВызватьИсключение "Unexpected mixed viewer rights";
КонецФункции'''


def write_generated_module(path, text):
    previous = path.read_bytes()
    bom = b'\xef\xbb\xbf' if previous.startswith(b'\xef\xbb\xbf') else b''
    ending = '\r\n' if b'\r\n' in previous else '\n'
    if previous.endswith(b'\n'):
        text += '\n'
    path.write_bytes(bom + text.replace('\n', ending).encode('utf-8'))


def run_case(args, root, control, initially_revoked):
    profile, mode, relative, frozen_sha = control
    SQL.require(mode == 'isolated', 'runtime permission control must be isolated')
    seed = (LAB / relative / '1Cv8.1CD').resolve(strict=True)
    SQL.require(seed.is_relative_to(LAB.resolve(strict=True)) and SQL.fixture.sha(seed) == frozen_sha, 'frozen seed differs')
    folder = root / (profile + ('-revoked' if initially_revoked else '-allowed')); folder.mkdir()
    identity = OWN.path_identity(folder)
    scratch = folder / 'scratch'; scratch.mkdir()
    scratch_identity = OWN.path_identity(scratch)
    runtime = Path(f'C:/Program Files/1cv8/{profile}/bin/1cv8.exe').resolve(strict=True)
    SQL.require(runtime.parent.parent.name == profile, 'wrong runtime path')
    receipt = {'profile': profile, 'initially_revoked': initially_revoked, 'retained_edit': args.retained_edit, 'frozen_sha256': frozen_sha,
               'runtime_sha256': SQL.fixture.sha(runtime), 'steps': [], 'runtime_observations': [],
               'native_source_invocations': 0, 'success': False}
    record = lambda: SQL.save(folder / 'manifest.json', receipt)
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env.update(PATH='', TEMP=str(scratch), TMP=str(scratch))
    password = secrets.token_hex(24) + 'Az9!'

    def candidate(label, arguments, accepted=True):
        SQL.reserve()
        result = subprocess.run([str(args.binary), *map(str, arguments)], cwd=scratch, env=env,
                                capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
        (folder / (label + '.stdout')).write_bytes(result.stdout)
        (folder / (label + '.stderr')).write_bytes(result.stderr)
        receipt['steps'].append({'label': label, 'exit': result.returncode,
                                 'stdout_sha256': SQL.fixture.sha(folder / (label + '.stdout')),
                                 'stderr_sha256': SQL.fixture.sha(folder / (label + '.stderr'))})
        record()
        SQL.require(not accepted or result.returncode == 0, label + ' refused')
        return result

    def enterprise(db, label, expected, provisioning=False):
        SQL.reserve()
        log = scratch / (label + '.log')
        command = [str(runtime), 'ENTERPRISE', '/F', str(db), '/DisableStartupMessages', '/DisableStartupDialogs',
                   '/Out', str(log), '/C', 'Provision:' + password if provisioning else 'VerifyViewerRights']
        if not provisioning:
            command.extend(('/N', 'ProbeReader', '/P', password))
        try:
            startup = subprocess.STARTUPINFO()
            startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            startup.wShowWindow = subprocess.SW_HIDE
            result = subprocess.run(command, cwd=scratch, env=env, capture_output=True,
                                    timeout=150, startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)
        except (OSError, subprocess.TimeoutExpired):
            raise RuntimeError(label + ' runtime did not complete') from None
        observed = log.read_bytes().decode('utf-8-sig', 'replace').strip() if log.is_file() else ''
        marker = observed if observed in (ADMIN_MARKER, ALLOW_MARKER, DENY_MARKER, 'RoleProbeFailed') else 'unexpected-or-missing'
        receipt['runtime_observations'].append({'label': label, 'exit': result.returncode, 'marker': marker,
                                                'expected': expected, 'matches': marker == expected and result.returncode == 0})
        record()
        SQL.require(marker == expected and result.returncode == 0, label + ' runtime observable differs')

    def preserved(label, before, after):
        SQL.reserve()
        result = subprocess.run([str(args.compare), str(before), str(after), '--require-assigned-users'],
                                cwd=scratch, env=env, capture_output=True, timeout=900,
                                creationflags=subprocess.CREATE_NO_WINDOW)
        # This comparator emits aggregate counts only, never user or authentication values.
        receipt['steps'].append({'label': label, 'exit': result.returncode,
                                 'stdout_sha256': hashlib.sha256(result.stdout).hexdigest(),
                                 'stderr_sha256': hashlib.sha256(result.stderr).hexdigest()})
        record()
        SQL.require(result.returncode == 0, label + ' user/application state differs')
        return result.stdout.decode('utf-8', 'replace').strip()

    try:
        copied = scratch / 'seed-file'; copied.mkdir()
        frozen_copy = copied / '1Cv8.1CD'; shutil.copyfile(seed, frozen_copy)
        source = scratch / 'source'
        candidate('seed-export', ['infobase', 'config', 'export', '--db-path=' + str(copied),
                                  '--platform=' + profile, '--data=' + str(scratch / 'candidate-data'), source])
        SQL.require(SQL.fixture.sha(frozen_copy) == SQL.fixture.sha(seed) == frozen_sha, 'seed changed')
        write_generated_module(source / 'Ext/ManagedApplicationModule.bsl', APP)
        write_generated_module(source / 'CommonModules/CovHandlers/Ext/Module.bsl', MODULE)
        allowed_rights = (source / FILE.RIGHTS).read_bytes()
        expected_rights = allowed_rights
        if initially_revoked:
            path = source / FILE.RIGHTS
            path.write_bytes(FILE.revoke_synthetic_catalog_rights(expected_rights))
            expected_rights = FILE.expected_canonical_revocation(expected_rights)
        receipt['source_hashes'] = FILE.source(source)
        record()
        db = scratch / 'db'; db.mkdir()
        common = ['--db-path=' + str(db), '--platform=' + profile, '--data=' + str(scratch / 'candidate-data')]
        candidate('create', ['infobase', 'create', *common, '--create-database', '--locale=en_US'])
        candidate('import', ['infobase', 'config', 'import', *common, source])
        candidate('apply', ['infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
        output = scratch / 'published'
        candidate('export', ['infobase', 'config', 'export', *common, output])
        observed = FILE.source(output)
        expected = FILE.source(source)
        SQL.require((output / FILE.RIGHTS).read_bytes() == expected_rights and
                    {name: digest for name, digest in observed.items() if name != FILE.RIGHTS} ==
                    {name: digest for name, digest in expected.items() if name != FILE.RIGHTS},
                    'published Rights or unrelated source differs from the measured projection')
        receipt['canonical_source_exact'] = True
        record()
        enterprise(db, 'provision', ADMIN_MARKER, provisioning=True)
        enterprise(db, 'viewer-startup', DENY_MARKER if initially_revoked else ALLOW_MARKER)
        if args.retained_edit:
            image = db / '1Cv8.1CD'
            baseline = output
            receipt['retained_directions'] = []
            for label, revoked in (('forward', not initially_revoked), ('inverse', initially_revoked)):
                selected = scratch / (label + '-source')
                shutil.copytree(baseline, selected)
                authored = FILE.revoke_synthetic_catalog_rights(allowed_rights) if revoked else allowed_rights
                canonical = FILE.expected_canonical_revocation(allowed_rights) if revoked else allowed_rights
                (selected / FILE.RIGHTS).write_bytes(authored)
                before = scratch / (label + '-before.1CD')
                shutil.copyfile(image, before)
                candidate(label + '-import', ['infobase', 'config', 'import', *common, selected])
                staged_sha = SQL.fixture.sha(image)
                result = candidate(label + '-apply', ['infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'], accepted=False)
                if result.returncode:
                    unchanged = SQL.fixture.sha(image) == staged_sha
                    receipt['refusal'] = {'direction': label, 'unchanged': unchanged, 'exit': result.returncode}
                    record()
                    SQL.require(unchanged, label + ' refused apply changed the staged image')
                    raise RuntimeError(label + ' retained Rights apply refused')
                counts = preserved(label + '-preserved-data', before, image)
                current = scratch / (label + '-export')
                candidate(label + '-export', ['infobase', 'config', 'export', *common, current])
                expected, actual = FILE.source(selected), FILE.source(current)
                SQL.require((current / FILE.RIGHTS).read_bytes() == canonical and
                            {name: digest for name, digest in actual.items() if name != FILE.RIGHTS} ==
                            {name: digest for name, digest in expected.items() if name != FILE.RIGHTS},
                            label + ' retained source differs')
                census = FILE.metadata_replay(baseline, current, profile, 'Role.ProbeViewer.Rights')
                applied_sha = SQL.fixture.sha(image)
                candidate(label + '-repeat', ['infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
                SQL.require(SQL.fixture.sha(image) == applied_sha, label + ' repeat changed the image')
                enterprise(db, label + '-viewer', DENY_MARKER if revoked else ALLOW_MARKER)
                receipt['retained_directions'].append({'direction': label, 'revoked': revoked,
                                                     'metadata': census, 'nonservice_counts': counts,
                                                     'source_exact': True, 'repeat_exact': True})
                record()
                baseline = current
        receipt['success'] = True
    except Exception as error:
        receipt['error'] = str(error).replace(password, '<redacted>')
    finally:
        record()
        try:
            SQL.require(SQL.fixture.sha(seed) == frozen_sha, 'frozen source changed')
            guard = subprocess.run([str(SQL.PS), '-NoProfile', '-NonInteractive', '-Command', OWN.scratch_process_guard_script([scratch_identity[0]])], capture_output=True, timeout=30)
            SQL.require(guard.returncode == 0, 'owned File scratch still in use')
            verified, inventory = OWN.scratch_inventory(scratch, identity)
            SQL.require(verified == scratch_identity, 'scratch identity changed')
            receipt['cleanup'] = {'inventory': inventory, 'free_before': shutil.disk_usage(LAB).free, 'removed': False}
            record()
            OWN.remove_verified_scratch(scratch, identity, verified)
            receipt['cleanup'].update(removed=True, free_after=shutil.disk_usage(LAB).free)
        except Exception as error:
            receipt.update(success=False, cleanup_error=str(error).replace(password, '<redacted>'))
        record()
    return {'profile': profile, 'initially_revoked': initially_revoked, 'retained_edit': args.retained_edit, 'success': receipt['success'],
            'error': receipt.get('error'), 'observations': receipt['runtime_observations'],
            'cleanup': receipt.get('cleanup'), 'receipt_sha256': SQL.fixture.sha(folder / 'manifest.json')}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--profile', action='append', choices=SQL.fixture.PROFILES)
    parser.add_argument('--retained-edit', action='store_true', help='Change and restore Rights in the populated synthetic database')
    parser.add_argument('--compare', type=Path, help='Counts-only preserved-data comparator (required for --retained-edit)')
    parser.add_argument('--compare-sha256')
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    SQL.require(__debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'owned F lab required')
    args.binary = args.binary.resolve(strict=True)
    SQL.require(args.binary.name == 'ibcmd-rs.exe' and SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'sealed candidate required')
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], env=env, timeout=30))
    SQL.require(build.get('package') == 'ibcmd-rs' and build.get('commit') == args.commit and build.get('dirty') is False, 'wrong clean candidate')
    if args.retained_edit:
        SQL.require(args.compare is not None and args.compare_sha256 is not None, 'retained edit requires the sealed counts-only comparator')
        args.compare = args.compare.resolve(strict=True)
        SQL.require(args.compare.name == 'laboratory_preserved_data.exe' and SQL.fixture.sha(args.compare) == args.compare_sha256.lower(), 'wrong counts-only comparator')
    controls = [x for x in FILE.CONTROLS if x[1] == 'isolated' and (not args.profile or x[0] in args.profile)]
    SQL.require(controls, 'no isolated controls')
    for profile, _, relative, digest in controls:
        SQL.require(SQL.fixture.sha(LAB / relative / '1Cv8.1CD') == digest, 'frozen control differs')
        SQL.require(Path(f'C:/Program Files/1cv8/{profile}/bin/1cv8.exe').is_file(), 'exact runtime missing')
    eligible = shutil.disk_usage(LAB).free >= SQL.RESERVE + 2 * SQL.GIB
    print(json.dumps({'cases': len(controls) * 2, 'native_source_invocations': 0, 'eligible': eligible}), flush=True)
    if not args.execute:
        return 0
    SQL.require(eligible and args.confirm_owned_targets, 'owned targets and reserve required')
    root = LAB / ('own-role-runtime-permissions-' + uuid.uuid4().hex); root.mkdir(); print(root, flush=True)
    index = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'runner_sha256': SQL.fixture.sha(Path(__file__)),
             'native_source_invocations': 0, 'cases': [], 'complete': False}
    SQL.save(root / 'manifest.json', index)
    for control in controls:
        for revoked in (False, True):
            case = run_case(args, root, control, revoked)
            index['cases'].append(case); SQL.save(root / 'manifest.json', index)
            print(case['profile'], 'revoked' if revoked else 'allowed', case['success'], flush=True)
            if not (case.get('cleanup') or {}).get('removed'):
                index['stopped_reason'] = 'previous owned cleanup not confirmed'; SQL.save(root / 'manifest.json', index)
                return 1
    index['complete'] = True; SQL.save(root / 'manifest.json', index)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in index['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
