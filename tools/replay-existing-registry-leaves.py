"""Read-only frozen native preimages, disposable own File lifecycle per leaf."""
from pathlib import Path
import argparse
import difflib
import hashlib
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
import xml.etree.ElementTree as ET
import zlib

sys.dont_write_bytecode = True
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--lab-root', type=Path, required=True)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--binary-sha256', required=True)
parser.add_argument('--reader', type=Path, required=True)
parser.add_argument('--reader-sha256', required=True)
parser.add_argument('--execute', action='store_true', help='write disposable own File copies; default validates frozen inputs only')
parser.add_argument('--matrix', choices=('retained','membership','roles','all'), default='retained',
                    help='select retained descriptor edits, isolated membership cohorts, or the Role cohort')
parser.add_argument('--controls', type=Path, help='immutable Role controls, required for roles')
parser.add_argument('--role-free-from-valid', action='store_true',
                    help='only first-Role cases, with a role-free preimage produced by own removal from a valid frozen empty-role control')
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

def registry_plain(snapshot):
    encoded=bytes.fromhex(registry_bytes(snapshot))
    decoder=zlib.decompressobj(-15)
    plain=decoder.decompress(encoded)+decoder.flush()
    assert decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail, 'registry does not contain exactly one complete raw-DEFLATE stream'
    return plain

def tree(root):
    return {p: h for p, h in native.tree(root).items() if p != 'ConfigDumpInfo.xml'}

MD = '{http://v8.1c.ru/8.3/MDClasses}'


def role_root(folder):
    root = ET.parse(folder/'Configuration.xml').getroot()
    config = root.find(MD+'Configuration')
    assert config is not None
    members = config.find(MD+'ChildObjects')
    defaults = config.find(MD+'Properties').find(MD+'DefaultRoles')
    assert members is not None and defaults is not None
    return root, members, defaults


def semantic_xml(node):
    text=node.text or ''
    tail=node.tail or ''
    return (node.tag,sorted(node.attrib.items()),text if text.strip() else '',
            tail if tail.strip() else '',[semantic_xml(child) for child in node])


def role_root_signature(folder):
    root,members,defaults=role_root(folder)
    roles=[node.text for node in members if node.tag==MD+'Role']
    assert len(roles)==len(set(roles))
    refs=[semantic_xml(node) for node in defaults]
    for node in list(members):
        if node.tag==MD+'Role':
            members.remove(node)
    for node in list(defaults):
        defaults.remove(node)
    return sorted(roles),refs,semantic_xml(root)


def prepare_role_edit(case, old, old_entry, target, target_entry, donor, initial, source, scratch):
    desired=scratch/'authored'
    native.prepare_source(case,target,desired,donor)
    expected=native.planned_source(case,target,target_entry,donor)
    assert native.tree(desired)==expected
    changed=native.source_delta(old_entry['source'],expected)
    shutil.copytree(initial,source)
    own_before=role_root_signature(initial)
    authored_before=role_root_signature(old/'source')
    authored_after=role_root_signature(desired)
    assert own_before[:2]==authored_before[:2], 'own baseline Role membership/default references differ'
    root=source/'Configuration.xml'
    data=root.read_bytes()
    if authored_before[0]!=authored_after[0] or authored_before[1]!=authored_after[1]:
        _,desired_members,_=role_root(desired)
        ordered=[node.text for node in desired_members if node.tag==MD+'Role']
        m=re.search(rb'<ChildObjects>(.*?)</ChildObjects>',data,re.S)
        assert m is not None
        children=m.group(1)
        if authored_before[0]!=authored_after[0]:
            # Match the canonical XML emitter's one-member-per-line format.
            # Inserting raw adjacent tags creates invalid source names for
            # the line-oriented configuration inventory reader.
            lines=list(re.finditer(rb'(?m)^\t\t\t<Role>[^<]*</Role>\r?\n',children))
            assert len(lines)==len(own_before[0])
            insert=b''.join(f'\t\t\t<Role>{name}</Role>\r\n'.encode() for name in ordered)
            if lines:
                assert all(a.end()==b.start() for a,b in zip(lines,lines[1:]))
                children=children[:lines[0].start()]+insert+children[lines[-1].end():]
            else:
                # The measured Role group follows SessionParameter and
                # precedes CommonTemplate in the schema's child XML order.
                earlier={b'Language',b'Subsystem',b'StyleItem',b'Style',b'CommonPicture',b'Interface',b'SessionParameter'}
                following=next((line for line in re.finditer(rb'(?m)^\t\t\t<(\w+)>[^<]*</\1>\r?\n',children) if line.group(1) not in earlier),None)
                assert following is not None, 'first Role fixture lacks a following root member'
                children=children[:following.start()]+insert+children[following.start():]
            data=data[:m.start(1)]+children+data[m.end(1):]
        if authored_before[1]!=authored_after[1]:
            pattern=rb'<DefaultRoles(?:\s*/>|>.*?</DefaultRoles>)'
            _,_,desired_defaults=role_root(desired)
            refs=[node.text for node in desired_defaults]
            if refs:
                assert all(ref and ref.startswith('Role.') for ref in refs)
                content=b''.join(f'\t\t\t\t<xr:Item xsi:type="xr:MDObjectRef">{ref}</xr:Item>\r\n'.encode() for ref in refs)
                desired_default=b'<DefaultRoles>\r\n'+content+b'\t\t\t</DefaultRoles>'
            else:
                desired_default=b'<DefaultRoles/>'
            data,count=re.subn(pattern,lambda _:desired_default,data,flags=re.S)
            assert count==1
        root.write_bytes(data)
    for relative in changed:
        if relative=='Configuration.xml':
            continue
        assert Path(relative).parts[0]=='Roles'
        edit=source/relative
        assert edit.resolve().is_relative_to(source.resolve())
        if relative not in expected:
            assert edit.is_file()
            edit.unlink()
        else:
            edit.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(desired/relative,edit)
    own_after=role_root_signature(source)
    assert own_after[:2]==authored_after[:2]
    assert own_after[2]==own_before[2], 'unrelated root properties or objects changed'
    return tree(source),changed


def role_export_differences(source,readback,expected,actual,changed):
    differences=[]
    for relative in sorted(expected.keys()|actual.keys()):
        if expected.get(relative)==actual.get(relative):
            continue
        if relative not in expected or relative not in actual:
            differences.append(relative)
        elif relative=='Configuration.xml' and relative in changed:
            if role_root_signature(source)!=role_root_signature(readback):
                differences.append(relative)
        elif relative in changed and relative.startswith('Roles/'):
            if semantic_xml(ET.parse(source/relative).getroot())!=semantic_xml(ET.parse(readback/relative).getroot()):
                differences.append(relative)
        else:
            differences.append(relative)
    return differences


if args.matrix=='roles':
    if not args.controls:
        parser.error('--controls is required for the Role matrix')
    plans=list(native.role_cohort_plans(lab,args.controls))
    if args.role_free_from_valid:
        # The independent historical roles-all preimages have a malformed
        # ordinary versions count. Keep their strict refusal as separate
        # evidence; obtain a role-free image by a real reversible removal.
        valid={p: (old,old_entry) for p,case,old,_,old_entry,_,_ in plans if case=='remove-last-role'}
        plans=[(p,case,*([valid[p][0]]*2),*([valid[p][1]]*2),donor)
               for p,case,_,_,_,_,donor in plans if case in native.FIRST_CASES]
else:
    if args.role_free_from_valid:
        parser.error('--role-free-from-valid requires --matrix roles')
    selected = set(native.RETAINED_DESCRIPTORS if args.matrix != 'membership' else ())
    if args.matrix != 'retained':
        selected.update(native.REGISTRY_ONLY_CASES)
    plans = [p for p in native.registry_cohort_plans(lab) if p[1] in selected]
if not args.execute:
    print('Validated', len(plans), 'frozen source cases; no writes')
    raise SystemExit(0)
check_space()
run = lab / ('own-'+args.matrix+('-from-valid' if args.role_free_from_valid else '')+'-registry-matrix-' + uuid.uuid4().hex)
run.mkdir()
build_info = subprocess.run([str(binary), 'build-info'], env=env, capture_output=True, check=True, timeout=30)
receipt = {'build_info': json.loads(build_info.stdout), 'binary_sha256': native.sha(binary), 'reader_sha256': native.sha(reader), 'driver_sha256': native.sha(driver), 'replay_sha256': native.sha(Path(__file__).resolve()), 'role_free_from_valid':args.role_free_from_valid, 'fixture_cases': len(plans), 'cases': []}

def save():
    (run/'manifest.json').write_text(json.dumps(receipt,indent=2,ensure_ascii=False),encoding='utf-8')

for profile, case, old, target, old_entry, target_entry, donor in plans:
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
            initial_source=root/'initial'
            config('export',initial_source)
            role_source,role_entry,role_target,role_target_entry=old,old_entry,target,target_entry
            if args.role_free_from_valid:
                assert case in native.FIRST_CASES
                setup=root/'setup'
                setup.mkdir()
                setup_edit=root/'setup-edit'
                expected_setup,changed_setup=prepare_role_edit('remove-last-role',old,old_entry,old,old_entry,None,initial_source,setup_edit,setup)
                config('import',setup_edit)
                config('apply','--force','--dynamic=disable')
                role_free=snapshot('role-free')
                assert tables(before)==tables(role_free) and not role_free['services']['CONFIGSAVE']
                role_source=root/'derived'
                role_source.mkdir()
                initial_source=role_source/'source'
                config('export',initial_source)
                assert not role_root_signature(initial_source)[0] and not role_root_signature(initial_source)[1]
                assert not role_export_differences(setup_edit,initial_source,expected_setup,tree(initial_source),changed_setup)
                before=role_free
                role_entry={'source':native.tree(initial_source)}
                role_target,role_target_entry=role_source,role_entry
                row['role_free_input_sha256']=native.sha(db)
                row['role_free_setup']=True
            initial=tree(initial_source)
            membership=case in native.REGISTRY_ONLY_CASES
            role_case=args.matrix=='roles'
            if role_case:
                security=('V8USERS','V8USERPWDPLCS','V8USERSMATKEYS','_USERSWORKHISTORY')
                counts={name:len(tables(before)[name]['data']['rows']) for name in security}
                assert all(count==0 for count in counts.values())
                row['security_counts']=counts
                expected,changed=prepare_role_edit(case,role_source,role_entry,role_target,role_target_entry,donor,initial_source,source,root)
                row['changed_source_paths']=changed
                row['before_source_sha256']=hashlib.sha256(json.dumps(initial,sort_keys=True).encode()).hexdigest()
            elif membership:
                expected,changed,baseline_diff=native.prepare_membership_export(case,old,old_entry,target,target_entry,source,initial_source,allow_retained_baseline_drift=True)
                row['changed_source_paths']=changed
                row['baseline_native_diff_paths']=baseline_diff
                row['baseline_native_equal']=not baseline_diff
                if baseline_diff:
                    diff_file=run/f'{profile}-{case}-baseline-diffs.txt'
                    with diff_file.open('x',encoding='utf-8',newline='\n') as handle:
                        for relative in baseline_diff:
                            native_xml=(old/'native-export'/relative).read_text(encoding='utf-8-sig').splitlines(keepends=True)
                            own_xml=(initial_source/relative).read_text(encoding='utf-8-sig').splitlines(keepends=True)
                            handle.writelines(difflib.unified_diff(native_xml,own_xml,fromfile='native/'+relative,tofile='own/'+relative))
                    row['baseline_diff_sha256']=native.sha(diff_file)
            else:
                shutil.copytree(initial_source,source)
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
            registry_check='registry_transition' if membership else 'registry_exact'
            row[registry_check]=registry_bytes(before)!=registry_bytes(after) if membership else registry_bytes(before)==registry_bytes(after)
            row['stage_empty']=not after['services']['CONFIGSAVE']
            config('export',root/'readback')
            actual=tree(root/'readback')
            row['xml_exact']=actual==expected
            row['xml_diff_paths']=sorted(k for k in actual.keys()|expected.keys() if actual.get(k)!=expected.get(k))
            if role_case:
                row['semantic_diff_paths']=role_export_differences(source,root/'readback',expected,actual,changed)
                row['semantic_export_equal']=not row['semantic_diff_paths']
            applied_image=native.sha(db)
            config('apply','--force','--dynamic=disable')
            row['repeat_exact']=native.sha(db)==applied_image
            required=['data_and_schema_exact',registry_check,'stage_empty','xml_exact','repeat_exact']
            if role_case:
                # The authored controls are not canonical native exports.
                # Record byte differences and separately compare semantics.
                required=['data_and_schema_exact','semantic_export_equal','stage_empty','repeat_exact']
            if membership or role_case:
                config('import',initial_source)
                config('apply','--force','--dynamic=disable')
                reverse=snapshot('reverse')
                row['reverse_data_schema_exact']=tables(before)==tables(reverse)
                row['reverse_registry_exact']=registry_bytes(before)==registry_bytes(reverse)
                before_plain,reverse_plain=registry_plain(before),registry_plain(reverse)
                row['reverse_registry_plain_exact']=before_plain==reverse_plain
                row['before_registry_plain_sha256']=hashlib.sha256(before_plain).hexdigest()
                row['reverse_registry_plain_sha256']=hashlib.sha256(reverse_plain).hexdigest()
                if before_plain!=reverse_plain:
                    diff_file=run/f'{profile}-{case}-reverse-registry-diff.txt'
                    with diff_file.open('x',encoding='utf-8',newline='\n') as handle:
                        handle.writelines(difflib.unified_diff(before_plain.decode('utf-8-sig').splitlines(keepends=True),reverse_plain.decode('utf-8-sig').splitlines(keepends=True),fromfile='before',tofile='reverse'))
                    row['reverse_registry_diff_sha256']=native.sha(diff_file)
                row['reverse_stage_empty']=not reverse['services']['CONFIGSAVE']
                config('export',root/'reverse-export')
                row['reverse_xml_exact']=tree(root/'reverse-export')==initial
                reverse_image=native.sha(db)
                config('apply','--force','--dynamic=disable')
                row['reverse_repeat_exact']=native.sha(db)==reverse_image
                required.extend(['reverse_data_schema_exact','reverse_registry_exact','reverse_stage_empty','reverse_xml_exact','reverse_repeat_exact'])
            row['strict_pass']=all(row[name] for name in required)
            if membership or role_case:
                row['logical_pass']=all(row[name] for name in required if name!='reverse_registry_exact') and row['reverse_registry_plain_exact']
                row['native_source_complete']=row['strict_pass'] and row.get('baseline_native_equal',False)
        except Exception as e:
            row['strict_pass']=False
            row['error']=str(e)
        finally:
            assert native.sha(old/'applied.1CD')==old_entry['applied_sha256']
            assert native.tree(old/'source')==old_entry['source'] and native.tree(target/'source')==target_entry['source']
            if donor is not None:
                folder,entry=donor
                assert native.sha(folder/'applied.1CD')==entry['applied_sha256'] and native.tree(folder/'source')==entry['source']
    save()
    print(profile,case,'PASS' if row['strict_pass'] else 'FAIL',row.get('error','')[-250:],flush=True)
receipt['complete']=True
receipt['passed']=sum(c['strict_pass'] for c in receipt['cases'])
save()
print('manifest',run/'manifest.json',native.sha(run/'manifest.json'), 'passed',receipt['passed'],'/',len(plans),flush=True)
raise SystemExit(0 if receipt['passed'] == len(plans) else 1)
