# Self-authored behavioral probe; no tool1cd code or ICU runtime is distributed here.
from pathlib import Path
import argparse,ctypes,os,json,hashlib,itertools,subprocess,collections
parser=argparse.ArgumentParser(description='Research #525: actual filedb name keys versus an existing ICU 4.6 runtime at SECONDARY.')
parser.add_argument('--icu-bin',type=Path,required=True)
parser.add_argument('--manual-exe',type=Path,required=True)
parser.add_argument('--output-dir',type=Path,required=True)
args=parser.parse_args()
ROOT=args.output_dir.resolve();ROOT.mkdir(parents=True,exist_ok=True)
BIN=args.icu_bin.resolve();EXE=args.manual_exe.resolve()
ALPHABET='0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-./_'
names=list(ALPHABET)+[''.join(x) for x in itertools.product(ALPHABET,repeat=2)]
for n in range(1,44):
 for stem in ['A','a','0','_','/','.','-','Aa','0-_/Az','CAS_GC_Info']:
  names.append((stem*((n+len(stem)-1)//len(stem)))[:n])
names+=['root','version','versions','CAS_GC_Info','cas_gc_info','CONFIGSAVE','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000.0']
names=list(dict.fromkeys(names))
rejected=['','a'*44,'a b','é','Ё','Й','中文','😀','a\\b','a:b','a@b']
locales=['en_US_POSIX','ru_RU']
cases=[]
for locale in locales:
 for name in names+rejected:cases.append({'locale':locale,'name':name,'part_no':0})
 for name in ['root','CAS_GC_Info','00000000-0000-0000-0000-000000000000.0']:
  for part in [1,7,4294967295]:cases.append({'locale':locale,'name':name,'part_no':part})
for locale in ['en_US','de_DE','tr_TR','ru','zz_ZZ']:
 for name in ['root','A','a','I','i','ı','İ','a-b','a_b','a.b','a/b','straße','Ё','Е']:
  cases.append({'locale':locale,'name':name,'part_no':0})
for i,case in enumerate(cases):case['id']=i
payload=''.join(f"{x['id']}\t{x['locale']}\t{x['name'].encode('utf-8').hex()}\t{x['part_no']}\n" for x in cases)
(ROOT/'ISSUE525-key-inputs.json').write_text(json.dumps(cases,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
run=subprocess.run([str(EXE)],input=payload,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,encoding='utf-8',check=True)
(ROOT/'ISSUE525-manual-key-output.tsv').write_text(run.stdout,encoding='utf-8')
manual={}
for line in run.stdout.splitlines():
 fields=line.split('\t',2);manual[int(fields[0])]=fields[1:]
assert len(manual)==len(cases),(len(manual),len(cases))
metadata={};results=[]
with os.add_dll_directory(str(BIN)):
 data=ctypes.CDLL(str(BIN/'icudt46.dll'));core=ctypes.CDLL(str(BIN/'icuuc46.dll'));lib=ctypes.CDLL(str(BIN/'icuin46.dll'))
 open_=lib.ucol_open_46;open_.argtypes=[ctypes.c_char_p,ctypes.POINTER(ctypes.c_int32)];open_.restype=ctypes.c_void_p
 close=lib.ucol_close_46;close.argtypes=[ctypes.c_void_p];close.restype=None
 strength=lib.ucol_setStrength_46;strength.argtypes=[ctypes.c_void_p,ctypes.c_int32];strength.restype=None
 getstrength=lib.ucol_getStrength_46;getstrength.argtypes=[ctypes.c_void_p];getstrength.restype=ctypes.c_int32
 sortkey=lib.ucol_getSortKey_46;sortkey.argtypes=[ctypes.c_void_p,ctypes.POINTER(ctypes.c_uint16),ctypes.c_int32,ctypes.POINTER(ctypes.c_uint8),ctypes.c_int32];sortkey.restype=ctypes.c_int32
 locale_=lib.ucol_getLocaleByType_46;locale_.argtypes=[ctypes.c_void_p,ctypes.c_int32,ctypes.POINTER(ctypes.c_int32)];locale_.restype=ctypes.c_char_p
 version=lib.ucol_getVersion_46;version.argtypes=[ctypes.c_void_p,ctypes.POINTER(ctypes.c_uint8)];version.restype=None
 uca=lib.ucol_getUCAVersion_46;uca.argtypes=version.argtypes;uca.restype=None
 for locale in dict.fromkeys(x['locale'] for x in cases):
  status=ctypes.c_int32(0);coll=open_(locale.encode('ascii'),ctypes.byref(status))
  if not coll or status.value>0:raise RuntimeError((locale,'ucol_open',status.value))
  try:
   strength(coll,1);assert getstrength(coll)==1
   actual=[]
   for kind in [0,1]:
    error=ctypes.c_int32(0);value=locale_(coll,kind,ctypes.byref(error));actual.append({'kind':kind,'locale':None if value is None else value.decode('ascii'),'status':error.value})
   cv=(ctypes.c_uint8*4)();uv=(ctypes.c_uint8*4)();version(coll,cv);uca(coll,uv)
   metadata[locale]={'open_status':status.value,'strength':getstrength(coll),'collator_version':list(cv),'uca_version':list(uv),'actual_and_valid_locale':actual}
   for case in (x for x in cases if x['locale']==locale):
    raw=case['name'].encode('utf-16-le');units=(ctypes.c_uint16*(len(raw)//2)).from_buffer_copy(raw)
    required=sortkey(coll,units,len(units),None,0);assert 1<=required<=4096
    buf=(ctypes.c_uint8*required)();written=sortkey(coll,units,len(units),buf,required);assert written==required
    key=bytes(buf);assert key[-1]==0
    own=manual[case['id']];result={**case,'manual_status':own[0],'icu_sort_key_hex':key.hex()}
    if own[0]=='KEY':
     full=bytes.fromhex(own[1]);assert len(full)==392
     end=full.index(0)+1;part=full[:end]
     result.update(manual_sort_key_hex=part.hex(),equal=part==key,manual_full_key_sha256=hashlib.sha256(full).hexdigest(),manual_key_bytes=len(full))
    else:result['equal']=None
    results.append(result)
  finally:close(coll)
summary={}
for locale in metadata:
 rows=[x for x in results if x['locale']==locale];admitted=[x for x in rows if x['manual_status']=='KEY']
 summary[locale]={'cases':len(rows),'manual_admitted':len(admitted),'byte_equal':sum(x['equal'] is True for x in admitted),'different':sum(x['equal'] is False for x in admitted),'manual_refused':len(rows)-len(admitted),'first_differences':[x for x in admitted if not x['equal']][:8]}
receipt={'manual_api':'ibcmd_filedb::index::config_key, real linked project rlib (not a formula port)','manual_probe_sha256':hashlib.sha256(EXE.read_bytes()).hexdigest(),'input_sha256':hashlib.sha256((ROOT/'ISSUE525-key-inputs.json').read_bytes()).hexdigest(),'source_base':'39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54','upstream_pin':'7c4b91cb7a7bb48a32be00b9f32afe740dada6e1','icu_api':'ucol_open_46 + ucol_setStrength_46(SECONDARY=1) + ucol_getSortKey_46','alphabet':ALPHABET,'unique_allowed_names':len(names),'case_count':len(cases),'metadata':metadata,'summary':summary,'not_run':{'ICU3.4':'no runtime found in scoped preinstalled software/PATH inventory; headers/import files are not runtime evidence','ICU4.0':'same blocker; no download/install or modern substitution'},'scope':'ICU name-sort-key component including terminal00; no claim of complete tool1cd composite index, B-tree writer or native apply parity','results':results}
(ROOT/'ISSUE525-icu-key-results.json').write_text(json.dumps(receipt,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
print(json.dumps({k:receipt[k] for k in ['unique_allowed_names','case_count','metadata','summary','not_run']},ensure_ascii=False,indent=2))
