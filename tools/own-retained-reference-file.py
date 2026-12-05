"""Own-only File CLI companion to the populated retained-reference SQL matrix.

Uses the same public source cohort, exact profile, exported source, staged
backup and actual restored-copy reapply. Populated File rows are independently
covered by file_apply::structural::tests::populated_reference_additions.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import uuid

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location('retained_refs', Path(__file__).with_name('own-retained-reference-sql.py'))
REF = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(REF)
OWN, SQL, LAB, HELPER = REF.OWN, REF.SQL, REF.LAB, REF.HELPER
require = REF.require


def sha_bytes(value):
    return hashlib.sha256(value).hexdigest()


def run_case(args, root, root_identity, profile, manifest, editor, declarations):
    work = root / ('file-' + profile)
    require(not work.exists(), 'disposable File case already exists')
    work.mkdir()
    identity = OWN.path_identity(work)
    case = {'profile': profile, 'success': False, 'steps': [], 'native_invocations': 0}
    manifest['cases'].append(case)
    save = lambda: SQL.save(root / 'manifest.json', manifest)
    save()
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    tmp = work / 'tmp'
    env.update(PATH='', TEMP=str(tmp), TMP=str(tmp))

    def invoke(label, database, *command):
        require(shutil.disk_usage(LAB).free >= SQL.RESERVE, 'lab reserve exhausted')
        require(database.resolve(strict=True).parent == identity[0] and OWN.path_identity(work) == identity,
                'unowned File database')
        argv = [args.binary, 'infobase', *command[:1], '--db-path=' + str(database),
                '--platform=' + profile, '--data=' + str(work / 'data'), *command[1:]]
        if command[0] == 'config':
            argv = [args.binary, 'infobase', 'config', command[1], '--db-path=' + str(database),
                    '--platform=' + profile, '--data=' + str(work / 'data'), *command[2:]]
        proc = subprocess.run([str(arg) for arg in argv], cwd=work, env=env, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=180, creationflags=subprocess.CREATE_NO_WINDOW)
        case['steps'].append({'label': label, 'exit': proc.returncode,
                              'stdout_sha256': sha_bytes(proc.stdout), 'stderr_sha256': sha_bytes(proc.stderr)})
        if proc.returncode:
            case['failure_stderr'] = proc.stderr.decode('utf8', 'replace')[:4000]
        save()
        print(profile, label, proc.returncode, flush=True)
        require(proc.returncode == 0, label + ' refused')

    try:
        tmp.mkdir()
        database = work / 'db'
        database.mkdir()
        source = work / 'source'
        REF.write_tree(source, REF.initial_source(profile))
        invoke('create', database, 'create', '--create-database', '--locale=en_US')
        invoke('initial-import', database, 'config', 'import', source)
        invoke('initial-apply', database, 'config', 'apply', '--dynamic=disable', '--force')
        original = work / 'original'
        invoke('baseline-export', database, 'config', 'export', original)
        baseline = REF.source_tree(original)
        edited = editor(profile, baseline)
        edit = work / 'edit'
        REF.write_tree(edit, edited)
        invoke('edit-import', database, 'config', 'import', edit)
        file = database / '1Cv8.1CD'
        staged = HELPER.sha(file)
        invoke('edit-apply', database, 'config', 'apply', '--dynamic=disable', '--force')
        backup = database / '1Cv8.1CD.ibcmd-rs.bak'
        require(HELPER.sha(backup) == staged, 'File recovery backup differs from staged preimage')
        out = work / 'out'
        invoke('edited-export', database, 'config', 'export', out)
        require(REF.source_tree(out) == edited, 'edited File source differs')
        before_ids, _ = OWN.dump_info((original/'ConfigDumpInfo.xml').read_bytes(), profile)
        after_ids, _ = OWN.dump_info((out/'ConfigDumpInfo.xml').read_bytes(), profile)
        require(all(after_ids.get(name)==value for name,value in before_ids.items()), 'retained File identity differs')
        require(set(after_ids)-set(before_ids) == set(declarations), 'File metadata census differs')
        for name, attr in declarations.items():
            require(after_ids[name][0] == str(attr), 'new File attribute UUID differs')
        settled = HELPER.sha(file)
        invoke('repeat', database, 'config', 'apply', '--dynamic=disable', '--force')
        require(HELPER.sha(file) == settled, 'File repeat changed database')
        expected_recovery = edited
        if args.retire_fields:
            # The removal preimage (including a populated-stage backup in
            # the engine tests) becomes the recovery target for this cohort.
            retire = work / 'retirement-source'
            REF.write_tree(retire, baseline)
            invoke('retirement-import', database, 'config', 'import', retire)
            staged = HELPER.sha(file)
            invoke('retirement-apply', database, 'config', 'apply', '--dynamic=disable', '--force')
            require(HELPER.sha(backup) == staged, 'File retirement backup differs from staged preimage')
            retirement_out = work / 'retirement-export'
            invoke('retirement-export', database, 'config', 'export', retirement_out)
            require(REF.source_tree(retirement_out) == baseline, 'retired File owner source differs')
            retired_ids, _ = OWN.dump_info((retirement_out/'ConfigDumpInfo.xml').read_bytes(), profile)
            require(retired_ids == before_ids, 'File retirement changed retained metadata identities')
            settled = HELPER.sha(file)
            invoke('retirement-repeat', database, 'config', 'apply', '--dynamic=disable', '--force')
            require(HELPER.sha(file) == settled, 'File retirement repeat changed database')
            expected_recovery = baseline
            case['retired_reference_attributes'] = len(declarations)
        restored = work / 'restored'
        restored.mkdir()
        restore_file = restored / file.name
        OWN.path_identity(backup)
        shutil.copyfile(backup, restore_file)
        require(HELPER.sha(restore_file) == staged, 'restored File is not the exact staged preimage')
        invoke('restored-reapply', restored, 'config', 'apply', '--dynamic=disable', '--force')
        recovery_out = work / 'recovered-out'
        invoke('restored-export', restored, 'config', 'export', recovery_out)
        require(REF.source_tree(recovery_out) == expected_recovery, 'restored File reapply differs')
        case.update(success=True, exact_export=True, exact_backup=True, byte_exact_repeat=True,
                    exact_restored_reapply=True, new_reference_attributes=len(declarations),
                    staged_sha256=staged, settled_sha256=settled)
        if not args.owner_fields:
            case['reference_families']=len(REF.TARGETS)
    except Exception as error:
        case['error'] = str(error)
    finally:
        case['cleanup'] = {'complete': False}
        save()
        try:
            free_before = shutil.disk_usage(LAB).free
            actual_identity, inventory = OWN.scratch_inventory(work, root_identity)
            require(actual_identity == identity, 'File case identity changed')
            case['cleanup']['inventory'] = inventory
            save()
            subprocess.run([str(SQL.PS), '-NoProfile', '-NonInteractive', '-Command',
                            OWN.scratch_process_guard_script([identity[0]])], check=True, capture_output=True, timeout=60,
                           creationflags=subprocess.CREATE_NO_WINDOW)
            OWN.remove_verified_scratch(work, root_identity, identity)
            case['cleanup'].update(complete=True, removed_bytes=inventory['bytes'], free_before=free_before,
                                   free_after=shutil.disk_usage(LAB).free)
        except Exception as error:
            case['cleanup']['error'] = str(error)
        save()
    return case['success'] and case['cleanup']['complete']


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    parser.add_argument('--owner-fields', action='store_true', help='composed retained Document and ExchangePlan own field cohort')
    parser.add_argument('--retire-fields', action='store_true', help='verify removal and recovery after the owner-field addition')
    args = parser.parse_args()
    require(not args.retire_fields or args.owner_fields, 'retirement cohort requires --owner-fields')
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:', 'owned F lab required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(), 'sealed candidate differs')
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary),'build-info'], env=env, timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False, 'sealed build identity differs')
    fixture = subprocess.check_output(['git','-C',str(REF.REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'], text=True, timeout=30).split()
    require(len(fixture)==4 and fixture[:2]==['160000','commit'] and subprocess.check_output(['git','-C',str(REF.REPO/'tests/fixtures/1c-fixtures'),'rev-parse','HEAD'],text=True,timeout=30).strip()==fixture[2], 'fixture checkout differs')
    eligible = shutil.disk_usage(LAB).free>=SQL.RESERVE+SQL.GIB
    print(json.dumps({'cases': len(REF.PROFILES), 'native_invocations': 0, 'eligible': eligible}), flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible, 'confirmed owned targets and lab reserve required')
    editor=REF.edit_source
    declarations={'Catalog.CovTemplate.Attribute.'+name:identity for name,identity in REF.ATTRIBUTES.values()}
    if args.owner_fields:
        spec=importlib.util.spec_from_file_location('reference_owners',Path(__file__).with_name('own-retained-reference-owners-sql.py'))
        owners=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(owners)
        editor=owners.edit_source
        declarations={kind+'.CovTemplate.Attribute.'+name:identity for kind,_,_,name,identity,_ in owners.OWNERS}
    root = LAB / ('own-retained-reference-file-' + uuid.uuid4().hex)
    root.mkdir()
    identity = OWN.path_identity(root)
    require(identity[0].parent == LAB.resolve(strict=True), 'File run escaped lab')
    manifest = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'fixture_commit': fixture[2],
                'runner_sha256': HELPER.sha(Path(__file__)), 'source_runner_sha256': HELPER.sha(Path(REF.__file__)),
                'cases': [], 'scope': 'owner-retirement' if args.retire_fields else ('owner-fields' if args.owner_fields else 'catalog-target-families'), 'native_invocations': 0, 'complete': False}
    for profile in REF.PROFILES:
        if not run_case(args, root, identity, profile, manifest,editor,declarations):
            print('case refused or cleanup incomplete', root/'manifest.json', flush=True)
            return 1
    manifest['complete'] = True
    SQL.save(root/'manifest.json', manifest)
    print('manifest', root/'manifest.json', HELPER.sha(root/'manifest.json'), flush=True)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
