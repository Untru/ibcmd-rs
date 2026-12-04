"""Own-only descriptive Role replay on frozen disposable assigned-user controls.

The verification helper compares nonservice rows and indexes in memory and
emits counts only. No user-security data is exported, written or hashed
separately. Each newly created disposable copy and its exports are pruned
immediately; the original controls, compact source hash maps and receipts
are retained. Dry run is the default.
"""

import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import uuid

HELPER = Path(__file__).with_name('own-retained-registry-sql.py')
spec = importlib.util.spec_from_file_location('own_registry', HELPER)
OWN = importlib.util.module_from_spec(spec)
spec.loader.exec_module(OWN)
SQL, LAB = OWN.SQL, OWN.LAB

CONTROLS = (
    ('8.3.27.2214', 'isolated', 'role-runtime-isolated-20261204/8.3.27.2214/base', 'fcdf849e696203f809ecc3e9e300d6df72884632002b96a6214d079b40570dbe'),
    ('8.5.1.1529', 'isolated', 'role-runtime-isolated-20261204/8.5.1.1529/base', 'c919424bf98cedcfab2865218b26621dc16a3c69f797b40b88531f867421415f'),
    ('8.3.27.2214', 'distributed', 'role-runtime-oracle-20261204-v2/8.3.27.2214/base-v4', '97995973ac5d39daa5101f4d2704a0af9f9b6e478cb274c98f96a9c00dbf133c'),
    ('8.5.1.1529', 'distributed', 'role-runtime-oracle-20261204-v2/8.5.1.1529/base-v4', 'e56f4bff7c6e9baa75e1ae4ed8d98efba23f0d9112961f1c246ee40c31a35373'),
)
ROLE = 'Roles/ProbeViewer.xml'
PEAK = 100 * SQL.MIB


def source(folder):
    return {name: digest for name, digest in SQL.fixture.tree(folder).items() if name != 'ConfigDumpInfo.xml'}


def metadata_replay(before, after, profile):
    original, old_versions = OWN.dump_info((before / 'ConfigDumpInfo.xml').read_bytes(), profile)
    observed, new_versions = OWN.dump_info((after / 'ConfigDumpInfo.xml').read_bytes(), profile)
    SQL.require(original == observed, 'ConfigDumpInfo identity census differs')
    changed = sorted(name for name in old_versions if old_versions[name] != new_versions[name])
    SQL.require(changed == ['Role.ProbeViewer'], 'unexpected ConfigDumpInfo generation delta')
    return {'identities': len(original), 'identity_sha256': OWN.identity_digest(original), 'changed_generations': changed}


def run_case(args, parent, plan):
    profile, mode, original, original_sha = plan
    folder = parent / f'{mode}-{profile}'
    folder.mkdir()
    identity = OWN.path_identity(folder)
    scratch = folder / 'scratch'
    scratch.mkdir()
    scratch_identity = OWN.path_identity(scratch)
    receipt = {'profile': profile, 'mode': mode, 'original_sha256': original_sha,
               'steps': [], 'stages': [], 'native_invocations': 0, 'success': False}
    record = lambda: SQL.save(folder / 'manifest.json', receipt)
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env.update(PATH='', TEMP=str(scratch), TMP=str(scratch))

    def call(label, executable, arguments):
        SQL.require(executable in (args.binary, args.compare), 'unexpected executable')
        SQL.reserve()
        argv = [str(executable), *map(str, arguments)]
        proc = subprocess.run(argv, cwd=scratch, env=env, capture_output=True, timeout=900)
        (folder / (label + '.stdout')).write_bytes(proc.stdout)
        (folder / (label + '.stderr')).write_bytes(proc.stderr)
        receipt['steps'].append({'label': label, 'argv': argv, 'exit': proc.returncode,
            'stdout_sha256': SQL.fixture.sha(folder / (label + '.stdout')), 'stderr_sha256': SQL.fixture.sha(folder / (label + '.stderr'))})
        record()
        SQL.require(proc.returncode == 0, label + ' refused; see retained receipt/log')
        return proc.stdout.decode('utf-8', 'replace').strip()

    try:
        SQL.require(SQL.fixture.sha(original) == original_sha, 'frozen assigned-user preimage changed')
        db = scratch / 'db'
        db.mkdir()
        image = db / '1Cv8.1CD'
        shutil.copyfile(original, image)
        SQL.require(SQL.fixture.sha(image) == original_sha, 'disposable copy differs')
        def config(label, action, *extra):
            return call(label, args.binary, ['infobase', 'config', action, '--db-path=' + str(db), '--platform=' + profile, '--data=' + str(scratch / 'candidate-data'), *extra])
        baseline = scratch / 'baseline'
        config('baseline-export', 'export', baseline)
        SQL.require(SQL.fixture.sha(image) == original_sha, 'read-only export changed File seed')
        before = source(baseline)
        receipt['baseline_source_hashes'] = before
        edited = scratch / 'edited'
        shutil.copytree(baseline, edited)
        role = edited / ROLE
        data = role.read_bytes()
        role.write_bytes(SQL.fixture.replace_bytes_once(data, b'<Comment/>', b'<Comment>Retained role metadata control</Comment>'))
        desired = source(edited)
        SQL.require([name for name in before.keys() | desired.keys() if before.get(name) != desired.get(name)] == [ROLE], 'edit changed unrelated files')
        for direction, selected in (('forward', edited), ('inverse', baseline)):
            config(direction + '-import', 'import', selected)
            config(direction + '-apply', 'apply', '--dynamic=disable', '--force')
            counts = call(direction + '-preserved-data', args.compare, [original, image, '--require-assigned-users'])
            output = scratch / direction
            config(direction + '-export', 'export', output)
            expected, actual = source(selected), source(output)
            SQL.require(expected == actual, 'source files differ')
            metadata = metadata_replay(baseline, output, profile)
            published = SQL.fixture.sha(image)
            config(direction + '-repeat', 'apply', '--dynamic=disable', '--force')
            SQL.require(SQL.fixture.sha(image) == published and SQL.fixture.sha(original) == original_sha, 'repeat or frozen original changed')
            receipt['stages'].append({'direction': direction, 'source_hashes': actual, 'config_dump_info_sha256': SQL.fixture.sha(output / 'ConfigDumpInfo.xml'),
                                      'metadata': metadata, 'image_sha256': published, 'unchanged_data_counts': counts, 'repeat_exact': True})
            record()
        SQL.require(SQL.fixture.sha(args.binary) == args.binary_sha256 and SQL.fixture.sha(args.compare) == args.compare_sha256, 'sealed executable changed')
        receipt['success'] = True
    except Exception as error:
        receipt['error'] = str(error)
    finally:
        record()
        try:
            SQL.require(SQL.fixture.sha(original) == original_sha, 'immutable original differs; retain investigation copy')
            guard = subprocess.run([str(SQL.PS), '-NoProfile', '-NonInteractive', '-Command', OWN.scratch_process_guard_script([scratch_identity[0]])], capture_output=True, timeout=30)
            SQL.require(guard.returncode == 0, 'owned File scratch still in use')
            verified, inventory = OWN.scratch_inventory(scratch, identity)
            SQL.require(verified == scratch_identity, 'scratch identity changed')
            receipt['cleanup'] = {'inventory': inventory, 'free_before': shutil.disk_usage(LAB).free, 'removed': False}
            record()
            OWN.remove_verified_scratch(scratch, identity, verified)
            receipt['cleanup'].update(removed=True, free_after=shutil.disk_usage(LAB).free)
        except Exception as error:
            receipt['cleanup_error'] = str(error)
            receipt['success'] = False
        record()
    return {'profile': profile, 'mode': mode, 'success': receipt['success'], 'error': receipt.get('error'),
            'cleanup': receipt.get('cleanup'), 'receipt_sha256': SQL.fixture.sha(folder / 'manifest.json')}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--compare', required=True, type=Path)
    parser.add_argument('--compare-sha256', required=True)
    parser.add_argument('--profile', action='append', choices=SQL.fixture.PROFILES)
    parser.add_argument('--mode', action='append', choices=('isolated', 'distributed'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    SQL.require(__debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'expected owned F laboratory with assertions')
    args.binary, args.compare = args.binary.resolve(strict=True), args.compare.resolve(strict=True)
    args.binary_sha256, args.compare_sha256 = args.binary_sha256.lower(), args.compare_sha256.lower()
    SQL.require(args.binary.name == 'ibcmd-rs.exe' and SQL.fixture.sha(args.binary) == args.binary_sha256, 'sealed candidate required')
    SQL.require(args.compare.name == 'laboratory_preserved_data.exe' and SQL.fixture.sha(args.compare) == args.compare_sha256, 'sealed counts-only comparator required')
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], env=env, timeout=30))
    SQL.require(build.get('commit') == args.commit and build.get('dirty') is False, 'candidate commit differs')
    plans = []
    for profile, mode, relative, sha in CONTROLS:
        if (args.profile and profile not in args.profile) or (args.mode and mode not in args.mode):
            continue
        original = (LAB / relative / '1Cv8.1CD').resolve(strict=True)
        SQL.require(original.is_relative_to(LAB.resolve(strict=True)) and SQL.fixture.sha(original) == sha, 'frozen assigned-user control differs')
        plans.append((profile, mode, original, sha))
    SQL.require(plans, 'no selected controls')
    free = shutil.disk_usage(LAB).free
    print(json.dumps({'mode': 'own_role_display_file', 'cases': len(plans), 'directions': len(plans)*2, 'native_invocations': 0, 'eligible': free >= SQL.RESERVE + PEAK}, indent=2), flush=True)
    if not args.execute:
        return 0
    SQL.require(args.confirm_owned_targets and free >= SQL.RESERVE + PEAK, 'explicit owned target confirmation/reserve required')
    parent = LAB / ('own-role-display-clean-' + uuid.uuid4().hex)
    parent.mkdir()
    index = {'build_info': build, 'candidate_sha256': args.binary_sha256, 'comparator_sha256': args.compare_sha256,
             'runner_sha256': SQL.fixture.sha(Path(__file__)), 'helper_sha256': SQL.fixture.sha(HELPER),
             'native_invocations': 0, 'cases': [], 'complete': False}
    SQL.save(parent / 'manifest.json', index)
    for plan in plans:
        entry = run_case(args, parent, plan)
        index['cases'].append(entry)
        SQL.save(parent / 'manifest.json', index)
        print(entry['profile'], entry['mode'], entry['success'], flush=True)
    index['complete'] = True
    SQL.save(parent / 'manifest.json', index)
    print('manifest', parent / 'manifest.json', SQL.fixture.sha(parent / 'manifest.json'), flush=True)
    return 0 if all(entry['success'] and entry['cleanup']['removed'] for entry in index['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
