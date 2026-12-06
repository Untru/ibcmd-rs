"""Replay the frozen metadata-check expectations without invoking native ibcmd.

Every historical image is copied into a new unique owned directory. The
normal and force commands must report the same historical integrity result
and leave the entire image byte-identical. Delete the copy immediately.
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import uuid


SPEC = importlib.util.spec_from_file_location('check_sql', Path(__file__).with_name('own-config-check-sql.py'))
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)
OWN, SQL, LAB = CHECK.OWN, CHECK.SQL, CHECK.LAB
REFERENCE = LAB / 'native-free-config-check-7df5204d1-edc6167a' / 'index.json'
REFERENCE_SHA = '46fd275d09bb6906070003ba8040ea432e0632f81a1a182ae99856c45717399e'


def run_case(args, root, number, item):
    profile, name = item['profile'], item['case']
    source = Path(item['path']).resolve(strict=True)
    SQL.require(source.is_relative_to(LAB.resolve(strict=True)) and SQL.fixture.sha(source) == item['before'], 'historical File image differs')
    parent = root / f'{number:03d}-{profile}-{name}'; parent.mkdir()
    identity = OWN.path_identity(parent)
    scratch = parent / 'scratch'; scratch.mkdir()
    scratch_identity = OWN.path_identity(scratch)
    receipt = {'profile': profile, 'case': name, 'historical_sha256': item['before'],
               'checks': [], 'native_invocations': 0, 'success': False}
    record = lambda: SQL.save(parent / 'manifest.json', receipt)
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env.update(PATH='', TEMP=str(scratch), TMP=str(scratch))
    try:
        db = scratch / 'db'; db.mkdir()
        copy = db / '1Cv8.1CD'; shutil.copyfile(source, copy)
        SQL.require(SQL.fixture.sha(copy) == item['before'], 'File copy differs')
        for force in (False, True):
            label = 'force' if force else 'normal'
            result = subprocess.run([str(args.binary), 'infobase', 'config', 'check', '--db-path=' + str(db),
                                     '--platform=' + profile, '--data=' + str(scratch / 'candidate-data'),
                                     *(['--force'] if force else [])], cwd=scratch, env=env,
                                    capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
            (parent / (label + '.stdout')).write_bytes(result.stdout)
            (parent / (label + '.stderr')).write_bytes(result.stderr)
            expected = item['native_exit'] == 0
            unchanged = SQL.fixture.sha(copy) == SQL.fixture.sha(source) == item['before']
            diagnostic = CHECK.DIAGNOSTIC in result.stderr.decode('utf-8', 'replace')
            no_export = not (scratch / 'configuration-check').exists()
            receipt['checks'].append({'label': label, 'exit': result.returncode, 'expected_success': expected,
                                       'unchanged': unchanged, 'integrity_diagnostic': diagnostic, 'no_export': no_export})
            record()
            SQL.require(unchanged and no_export and ((result.returncode == 0) == expected)
                        and (expected or diagnostic), 'historical check contract differs')
        receipt['success'] = True
    except Exception as error:
        receipt['error'] = str(error)
    finally:
        record()
        try:
            SQL.require(SQL.fixture.sha(source) == item['before'], 'frozen original changed')
            guard = subprocess.run([str(SQL.PS), '-NoProfile', '-NonInteractive', '-Command', OWN.scratch_process_guard_script([scratch_identity[0]])], capture_output=True, timeout=30)
            SQL.require(guard.returncode == 0, 'owned File scratch still in use')
            verified, inventory = OWN.scratch_inventory(scratch, identity)
            SQL.require(verified == scratch_identity, 'scratch identity differs')
            receipt['cleanup'] = {'inventory': inventory, 'free_before': shutil.disk_usage(LAB).free, 'removed': False}; record()
            OWN.remove_verified_scratch(scratch, identity, verified)
            receipt['cleanup'].update(removed=True, free_after=shutil.disk_usage(LAB).free)
        except Exception as error:
            receipt.update(success=False, cleanup_error=str(error))
        record()
    return {'profile': profile, 'case': name, 'success': receipt['success'], 'error': receipt.get('error'),
            'checks': receipt['checks'], 'cleanup': receipt.get('cleanup'),
            'receipt_sha256': SQL.fixture.sha(parent / 'manifest.json')}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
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
    SQL.require(SQL.fixture.sha(REFERENCE) == REFERENCE_SHA, 'historical index differs')
    cases = json.loads(REFERENCE.read_bytes())['cases']
    SQL.require(len(cases) == 48 and all(item['pass'] and item['unchanged'] for item in cases), 'incomplete historical index')
    peak = 0
    for item in cases:
        image = Path(item['path']).resolve(strict=True)
        SQL.require(image.is_relative_to(LAB.resolve(strict=True)) and SQL.fixture.sha(image) == item['before'], 'historical image differs')
        peak = max(peak, image.stat().st_size)
    eligible = shutil.disk_usage(LAB).free >= SQL.RESERVE + peak * 3 + 128 * SQL.MIB
    print(json.dumps({'cases': len(cases), 'checks': len(cases)*2, 'native_invocations': 0, 'eligible': eligible}), flush=True)
    if not args.execute:
        return 0
    SQL.require(eligible and args.confirm_owned_targets, 'owned targets and reserve required')
    root = LAB / ('own-config-check-file-' + uuid.uuid4().hex); root.mkdir(); print(root, flush=True)
    index = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'reference_sha256': REFERENCE_SHA,
             'runner_sha256': SQL.fixture.sha(Path(__file__)), 'native_invocations': 0, 'cases': [], 'complete': False}
    SQL.save(root / 'manifest.json', index)
    for number, item in enumerate(cases):
        SQL.reserve()
        case = run_case(args, root, number, item)
        index['cases'].append(case); SQL.save(root / 'manifest.json', index)
        print(case['profile'], case['case'], case['success'], flush=True)
        if not (case.get('cleanup') or {}).get('removed'):
            index['stopped_reason'] = 'previous owned cleanup not confirmed'; SQL.save(root / 'manifest.json', index)
            return 1
    index['complete'] = True; SQL.save(root / 'manifest.json', index)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in index['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
