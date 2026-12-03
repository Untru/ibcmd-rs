"""Read-only frozen native preimages, disposable own File lifecycle per leaf."""
from pathlib import Path
import argparse
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

sys.dont_write_bytecode = True
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--lab-root', type=Path, required=True)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--binary-sha256', required=True)
parser.add_argument('--reader', type=Path, required=True)
parser.add_argument('--reader-sha256', required=True)
parser.add_argument('--execute', action='store_true', help='write disposable own File copies; default validates frozen inputs only')
args = parser.parse_args()
lab = args.lab_root.resolve(strict=True)
assert lab.is_dir() and os.name == 'nt' and lab.drive.upper() == 'F:'
repo = Path(__file__).resolve().parents[1]
binary, reader = (p.resolve(strict=True) for p in (args.binary, args.reader))
driver = repo / 'tools/native-role-lifecycle.py'
spec = importlib.util.spec_from_file_location('lifecycle', driver)
native = importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)
assert native.sha(binary) == args.binary_sha256.lower()
assert native.sha(reader) == args.reader_sha256.lower()
reserve = 15 * 1024**3
allowance = 30 * 1024**2
registry = '1a621f0f-5568-4183-bd9f-f6ef670e7090.si'
env = dict(os.environ, PATH='')
for key in list(env):
    if key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_')):
        del env[key]

def check_space():
    if shutil.disk_usage(lab).free < reserve + allowance:
        raise RuntimeError('insufficient F reserve for one disposable 4 MB fixture')

def tables(snapshot):
    return {t['name']: t for t in snapshot['tables'] if t['name'] not in ('CONFIG','CONFIGSAVE','PARAMS','FILES')}

def registry_bytes(snapshot):
    parts = sorted((r for r in snapshot['services']['PARAMS'] if r['name'].lower() == registry), key=lambda row: row['part'])
    assert parts
    return ''.join(p['hex'] for p in parts)

def tree(root):
    return {p: h for p, h in native.tree(root).items() if p != 'ConfigDumpInfo.xml'}

plans = [p for p in native.registry_cohort_plans(lab) if p[1] in native.RETAINED_DESCRIPTORS]
if not args.execute:
    print('Validated', len(plans), 'frozen source cases; no writes')
    raise SystemExit(0)
check_space()
run = lab / ('own-retained-registry-matrix-' + uuid.uuid4().hex)
run.mkdir()
build_info = subprocess.run([str(binary), 'build-info'], env=env, capture_output=True, check=True, timeout=30)
receipt = {'build_info': json.loads(build_info.stdout), 'binary_sha256': native.sha(binary), 'reader_sha256': native.sha(reader), 'driver_sha256': native.sha(driver), 'fixture_cases': len(plans), 'cases': []}

def save():
    (run/'manifest.json').write_text(json.dumps(receipt,indent=2,ensure_ascii=False),encoding='utf-8')

for profile, case, old, _, old_entry, _, _ in plans:
    check_space()
    row = {'profile': profile, 'case': case, 'input_sha256': old_entry['applied_sha256'], 'steps': []}
    receipt['cases'].append(row)
    with tempfile.TemporaryDirectory(prefix='root-leaf-owned-', dir=lab) as temporary:
        root = Path(temporary).resolve(strict=True)
        assert root.parent == lab
        base = root/'base'
        base.mkdir()
        temp_dir = root/'tmp'
        temp_dir.mkdir()
        case_env = dict(env, TEMP=str(temp_dir), TMP=str(temp_dir))
        db = base/'1Cv8.1CD'
        shutil.copyfile(old/'applied.1CD',db)
        assert native.sha(db) == old_entry['applied_sha256']
        log = run / f'{profile}-{case}.log'
        def call(name, argv):
            st = time.monotonic()
            result = subprocess.run([str(a) for a in argv],env=case_env,cwd=root,capture_output=True,timeout=180)
            with log.open('ab') as handle:
                handle.write((name+f': {result.returncode}\n').encode())
                handle.write(result.stdout + result.stderr + b'\n')
            row['steps'].append({'name':name,'exit':result.returncode,'seconds':round(time.monotonic()-st,3)})
            if result.returncode:
                raise RuntimeError(name+': '+(result.stderr or result.stdout).decode('utf-8','replace')[-700:])
        def config(command,*args):
            call(command,[binary,'infobase','config',command,f'--platform={profile}',f'--db-path={base}',f'--data={root / "data"}',*args])
        def snapshot(label):
            path=root/(label+'.json')
            call('snapshot-'+label,[reader,db,path])
            row[label+'_snapshot_sha256']=native.sha(path)
            return json.loads(path.read_bytes())
        try:
            before=snapshot('before')
            source=root/'edit'
            config('export',source)
            initial=tree(source)
            relative,prior,next_value=native.RETAINED_DESCRIPTORS[case]
            path=source/relative
            path.write_bytes(native.replace_bytes_once(path.read_bytes(),prior,next_value))
            expected=tree(source)
            assert native.verified_delta(case,initial,expected) == [relative]
            config('import',source)
            staged_image=native.sha(db)
            try:
                config('apply','--force','--dynamic=disable')
            except Exception:
                row['apply_refusal_preserved_stage'] = native.sha(db) == staged_image
                raise
            after=snapshot('after')
            row['data_and_schema_exact']=tables(before)==tables(after)
            row['registry_exact']=registry_bytes(before)==registry_bytes(after)
            row['stage_empty']=not after['services']['CONFIGSAVE']
            config('export',root/'readback')
            actual=tree(root/'readback')
            row['xml_exact']=actual==expected
            row['xml_diff_paths']=sorted(k for k in actual.keys()|expected.keys() if actual.get(k)!=expected.get(k))
            applied_image=native.sha(db)
            config('apply','--force','--dynamic=disable')
            row['repeat_exact']=native.sha(db)==applied_image
            row['strict_pass']=all(row[name] for name in ('data_and_schema_exact','registry_exact','stage_empty','xml_exact','repeat_exact'))
        except Exception as e:
            row['strict_pass']=False
            row['error']=str(e)
        finally:
            assert native.sha(old/'applied.1CD')==old_entry['applied_sha256']
    save()
    print(profile,case,'PASS' if row['strict_pass'] else 'FAIL',row.get('error','')[-250:],flush=True)
receipt['complete']=True
receipt['passed']=sum(c['strict_pass'] for c in receipt['cases'])
save()
print('manifest',run/'manifest.json',native.sha(run/'manifest.json'), 'passed',receipt['passed'],'/',len(plans),flush=True)
raise SystemExit(0 if receipt['passed'] == len(plans) else 1)
