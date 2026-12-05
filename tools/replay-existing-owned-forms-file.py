"""Own-only replay of immutable native stage images captured before the source I/O rule.
All mutation is ibcmd-rs on new disposable File copies. No native executable.
"""
from pathlib import Path
import argparse,hashlib,json,os,shutil,subprocess,time,uuid,zlib

if not __debug__:
    raise RuntimeError('custody assertions must be enabled')

LAB=Path('F:/ibcmd-autonomy-817').resolve(strict=True)
READER=LAB/'bootstrap/common-resources-4297a47a81/service-reader.exe'
READER_SHA='f4379ece166d8247d779a96483122c6a7b37252c259c444cf2c55e350ce30df9'
ROOT=LAB/'native-owned-form-existing-lifecycle-ab42db6ace'
INVERSE=LAB/'native-owned-form-27-inverse-be07a91648'
HASHES={ROOT:'aea02867fac0e343bb5584dec3bddb5eacc5df63fdd2b72c7997a4172a3dd11e',INVERSE:'ea888cb166fd4fedd4eb66487c21b089283601c71569ad06cfb108baa4a891e1'}
GUARD=15*1024**3
KEYS=['1a621f0f-5568-4183-bd9f-f6ef670e7090.si','c4629235-4823-4320-b8b5-1d08f4c6d612.si','facbfffe-feb2-4d30-8930-a557b185e5c4.si']

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def reserve():assert shutil.disk_usage(LAB).free>=GUARD,'F reserve'
def packed(snapshot,table):
    names={r['name'].lower() for r in snapshot['services'][table]}
    return {n:b''.join(bytes.fromhex(r['hex']) for r in sorted((x for x in snapshot['services'][table] if x['name'].lower()==n),key=lambda x:x['part'])) for n in names}
def plain(bytes):return zlib.decompress(bytes,-15)
def physical(s):return {t['name']:t for t in s['tables'] if t['name'].upper() not in ('CONFIG','CONFIGSAVE','FILES','PARAMS')}
def load(p):return json.loads(p.read_bytes())


def frozen_states(profile, donor):
    if donor==INVERSE:
        return load(donor/'manifest.json')['states']
    assert donor==ROOT/profile
    return load(ROOT/'manifest.json')['profiles'][profile]['states']


def bind_case(profile, case, donor):
    states=frozen_states(profile, donor)
    for label in (case+'-before',case+'-staged',case+'-applied'):
        assert sha(donor/(label+'.1CD'))==states[label]['db_sha256'],'frozen File identity differs'
        assert sha(donor/(label+'-rows.json'))==states[label]['rows_sha256'],'frozen rows identity differs'

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--binary',type=Path,required=True);parser.add_argument('--sha256',required=True);parser.add_argument('--only');parser.add_argument('--commit',required=True);parser.add_argument('--execute',action='store_true');parser.add_argument('--confirm-owned-targets',action='store_true');args=parser.parse_args();binary=args.binary.resolve(strict=True)
    assert sha(binary)==args.sha256.lower() and sha(READER)==READER_SHA
    for p,digest in HASHES.items():assert sha(p/'manifest.json')==digest
    reserve();root=LAB/('own-owned-form-frozen-stage-'+uuid.uuid4().hex[:10])
    receipt={'binary_sha256':sha(binary),'reader_sha256':READER_SHA,'oracle_manifests':{p.name:h for p,h in HASHES.items()},'script_sha256':sha(Path(__file__)),'cases':[]}
    env=dict(os.environ,PATH='');
    for key in list(env):
        if key.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_')):del env[key]
    receipt['build_info']=json.loads(subprocess.check_output([str(binary),'build-info'],env=env))
    assert receipt['build_info'].get('commit')==args.commit and receipt['build_info'].get('dirty') is False
    cases=[]
    for profile in ('8.3.27.2214','8.5.1.1529'):
        p=ROOT/profile
        for case in ('add','edit','restore','bodyless','body-restore','remove'):
            if (p/(case+'-applied-rows.json')).is_file():cases.append((profile,case,p))
    cases.extend(('8.3.27.2214',case,INVERSE) for case in ('remove','cf-restore'))
    cases=[c for c in cases if not args.only or args.only in c[0]+'/'+c[1]]
    assert cases,'no matching cases'
    for profile,case,donor in cases:bind_case(profile,case,donor)
    peak=len(cases)*64*1024**2
    free=shutil.disk_usage(LAB).free
    print(json.dumps({'native_invocations':0,'cases':len(cases),'reserve_bytes':GUARD,'peak_allowance':peak,'eligible':free>=GUARD+peak}),flush=True)
    if not args.execute:return 0
    assert args.confirm_owned_targets and free>=GUARD+peak
    root.mkdir();print(root,flush=True)
    def save():(root/'manifest.json').write_text(json.dumps(receipt,indent=2),encoding='utf-8')
    save()
    for profile,case,donor in cases:
        reserve();bind_case(profile,case,donor);work=root/(profile+'-'+case);work.mkdir();base=work/'base';base.mkdir();tmp=work/'tmp';tmp.mkdir(); e=dict(env,TEMP=str(tmp),TMP=str(tmp))
        stage=donor/(case+'-staged.1CD');before=donor/(case+'-before-rows.json');target=donor/(case+'-applied-rows.json');db=base/'1Cv8.1CD';shutil.copyfile(stage,db)
        assert sha(db)==sha(stage),'disposable File copy differs'
        r={'profile':profile,'case':case,'stage_sha256':sha(stage),'native_postimage_sha256':sha(target),'steps':[]};receipt['cases'].append(r);save()
        def run(label,exe,argv):
            reserve(); start=time.monotonic(); result=subprocess.run([str(exe),*map(str,argv)],cwd=work,env=e,capture_output=True,timeout=180,creationflags=subprocess.CREATE_NO_WINDOW)
            (work/(label+'.stdout')).write_bytes(result.stdout);(work/(label+'.stderr')).write_bytes(result.stderr);r['steps'].append({'name':label,'code':result.returncode,'seconds':round(time.monotonic()-start,3)});save();return result.returncode
        try:
            command=['infobase','config','apply','--db-path='+str(base),'--platform='+profile,'--dynamic=disable','--force']
            code=run('apply',binary,command);r['apply']=code
            if code:
                r['unchanged']=sha(db)==r['stage_sha256']; print(profile,case,'REFUSED',r['unchanged'],flush=True);save();continue
            assert run('readback',READER,[db,work/'readback.json'])==0
            a=load(work/'readback.json'); b=load(target); old=load(donor/(case+'-staged-rows.json'))
            ap=packed(a,'PARAMS');bp=packed(b,'PARAMS');op=packed(old,'PARAMS');ac=packed(a,'CONFIG');bc=packed(b,'CONFIG')
            r['application_physical_equal']=physical(a)==physical(b)==physical(old)
            r['dbnames_equal']=ap['dbnames']==bp['dbnames']==op['dbnames']
            r['service_plain_equal']={k:plain(ap[k])==plain(bp[k]) for k in KEYS}
            r['all_si_plain_differences']=[k for k in set(ap)|set(bp) if k.endswith('.si') and (k not in ap or k not in bp or plain(ap[k])!=plain(bp[k]))]
            r['opaque_ui_preserved']={k:ap.get(k)==op.get(k) for k in set(ap)|set(op) if k.endswith('.ui')}
            r['config_packed_differences']=sorted(k for k in set(ac)|set(bc) if ac.get(k)!=bc.get(k))
            r['config_plain_differences']=sorted(k for k in set(ac)|set(bc) if k not in ac or k not in bc or plain(ac[k])!=plain(bc[k]))
            r['staged_empty']=not a['services']['CONFIGSAVE'];digest=sha(db);r['repeat']=run('repeat',binary,command);r['repeat_unchanged']=sha(db)==digest
            r['passed']=r['application_physical_equal'] and r['dbnames_equal'] and not r['all_si_plain_differences'] and not r['config_plain_differences'] and r['staged_empty'] and r['repeat']==0 and r['repeat_unchanged'] and all(r['opaque_ui_preserved'].values())
            print(profile,case,'PASS' if r['passed'] else 'DIFFER',flush=True)
        except Exception as ex:r['error']=str(ex);print(profile,case,'ERROR',str(ex),flush=True)
        bind_case(profile,case,donor)
        save()
    print('manifest',sha(root/'manifest.json'),flush=True)

if __name__=='__main__':main()
