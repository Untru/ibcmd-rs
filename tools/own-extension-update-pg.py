"""Own-only compact PostgreSQL extension-property replay (#817).

Replay the *settled* synthetic native SQL graph, not a new native oracle.
The independently captured SQL controls have no before/after mutation pair;
this exercises actual own SQL transactions and the measured wire semantics.
Dry run is read-only. No MSSQL, native executable, or customer infobase route.
"""
import argparse
import base64
import copy
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'physical_owners', Path(__file__).with_name('own-retained-physical-owners-sql.py'))
PHYS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PHYS)
SQL, OWN, LAB, HELPER = PHYS.SQL, PHYS.OWN, PHYS.LAB, PHYS.HELPER
require = PHYS.require
PROFILES = ('8.3.27.2214', '8.5.1.1529')
FORMATS = dict(zip(PROFILES, ('80327', '80501'), strict=True))
ORACLE = LAB/'extension-list-controls-20261203-rootfooter'/'sql-replay-c98cff074f'
INDEX_SHA = 'dae62000f0dcf34a94ea5c2e9e45fde85c2f5a2ad1da3b27127e89ed97967f97'
NAMES = ('CoverageListPatch', 'ТестСписок', 'AlphaCustom')
SELECTED = NAMES[0]
PURPOSES = (0, 2, 1)
ZERO_DATE = '0001-01-01T00:00:00'
QUOTED = 'Probe "Quoted"\\Path'
EMPTY_TABLES = ('config', 'configsave', 'configcassave', '_extensionsinfongs',
                '_extensionsrestruct', '_extensionsrestructngs','_yearoffset')
SEED_TABLES = ('configcas', '_extensionsinfo')
REGISTRY_FIELDS = {'_idrref', '_extensionorder', '_extname', '_updatetime',
                   '_extensionusepurpose', '_extensionscope', '_extensionzippedinfo',
                   '_masternode', '_usedindistributedinfobase', '_version'}
CAS_FIELDS = {'filename', 'creation', 'modified', 'attributes', 'datasize', 'binarydata', 'partno'}
# Measured envelope grammar in ibcmd-schema::extension_registry::ExtensionRegistryLayout.
# Only the independent test expectation uses these offsets; nothing is written to a
# registry blob by the replay runner except verbatim frozen rows during seed.
MAGIC = bytes.fromhex('43c29a14')
PREFIX = 24
PRIOR = slice(27, 35)
SAFE = 35
PROFILE = 36
TRAILER = 3
UNSAFE_HEADERS = {False: bytes.fromhex('a19a08'), True: bytes.fromhex('a29a08')}
MARKER = {False: 0x81, True: 0x82}
STEPS = (('unsafe-action-protection', True), ('safe-mode', False), ('active', True),
         ('security-profile-name', 'ТестПрофиль'), ('security-profile-name', QUOTED),
         ('used-in-distributed-infobase', False))
# The runtime error is the actual acknowledged rollback context from
# extension_update/sql.rs; parser refusals are printed without that context.
ROLLED_BACK = '[ERROR] PostgreSQL extension update rolled back: '
ORDINARY_REFUSALS = (
    ('refuse-scope',('--name='+SELECTED,'--scope=data-separation'),
     ROLLED_BACK+'изменение области действия расширения на РазделениеДанных не поддерживается для локального реестра'),
    ('refuse-unknown-name',('--name=Absent','--active=no'),ROLLED_BACK+'расширение конфигурации не найдено'),
    ('refuse-duplicate',('--name='+SELECTED,'--active=yes','--active=no'),'Повторный параметр: --active'),
    ('refuse-flag',('--name='+SELECTED,'--active=unknown'),'Некорректное значение параметра: active'),
)


def digest(value):
    return hashlib.sha256(value).hexdigest()


def bytea(value):
    require(isinstance(value, str) and re.fullmatch(r'\\x(?:[0-9a-f]{2})*', value),
            'unexpected PostgreSQL bytea encoding')
    return bytes.fromhex(value[2:])


def atom(value):
    return PHYS.atom(value)


def parse_snapshot(text):
    """The pinned psql receipt is a catalog preamble, then table|JSON row lines."""
    result = {}
    current = None
    for line in text.splitlines():
        match = re.fullmatch(r'([a-z_][a-z0-9_]*)\|(\{.*\}|)', line)
        if match:
            current, first = match.groups()
            require(current not in result, 'duplicate table in frozen snapshot')
            result[current] = []
            values = [first] if first else []
        elif current is not None:
            require(line.startswith('{') and line.endswith('}'), 'truncated frozen row census')
            values = [line]
        else:
            continue
        for value in values:
            try:
                row = SQL.read_json(value)
            except ValueError as error:
                raise RuntimeError('invalid JSON row in frozen snapshot') from error
            require(isinstance(row, dict), 'non-object frozen row')
            result[current].append(row)
    require(result, 'no table census in frozen snapshot')
    return result


def counted(blob, at, limit, *, empty=False):
    require(at < limit, 'truncated registry counted field')
    if empty and blob[at] == 0x81:
        return '', at+1
    marker = blob[at]
    require(marker in (0x9a, 0x97) and at+2 <= limit, 'unknown counted registry field')
    width, encoding = (1, 'utf-8') if marker == 0x9a else (2, 'utf-16-le')
    end = at+2+blob[at+1]*width
    require(end <= limit, 'truncated registry counted payload')
    try:
        return blob[at+2:end].decode(encoding), end
    except UnicodeDecodeError as error:
        raise RuntimeError('invalid registry string units') from error


def decode_envelope(blob):
    require(len(blob) > PROFILE+TRAILER+2 and blob[:4] == MAGIC,
            'unclassified active registry envelope')
    root = blob[4:PREFIX].hex()
    require(root != '0'*40, 'inactive/unpublished CAS root')
    headers = [flag for flag, header in UNSAFE_HEADERS.items() if blob[PREFIX:PRIOR.start] == header]
    require(len(headers) == 1 and blob[SAFE] in MARKER.values()
            and blob[-TRAILER] in MARKER.values() and blob[-2] in MARKER.values()
            and blob[-1] == 0x20, 'unknown registry flags/trailer')
    limit = len(blob)-TRAILER
    profile, end = counted(blob, PROFILE, limit, empty=True)
    metadata, metadata_end = counted(blob, end, limit)
    require(metadata and metadata_end < limit, 'missing registry metadata/version')
    version, version_end = counted(blob, metadata_end, limit, empty=True)
    require(version_end == limit and blob[metadata_end] in (0x81, 0x9a), 'unknown registry version framing')
    return {'root': root, 'prior': int.from_bytes(blob[PRIOR], 'big'),
            'unsafe-action-protection': headers[0], 'safe-mode': blob[SAFE] == MARKER[True],
            'active': blob[-TRAILER] == MARKER[True], 'profile': profile, 'profile_end': end,
            'metadata': metadata, 'version': version}


def registry_rows(rows):
    result = {}
    for row in rows:
        require(set(row) == REGISTRY_FIELDS and len(bytea(row['_idrref'])) == 16
                and bytea(row['_idrref']) != bytes(16) and row['_extname'] not in result,
                'invalid/duplicate registry row shape')
        require(type(row['_version']) is int and type(row['_usedindistributedinfobase']) is bool
                and type(row['_extensionorder']) is int and type(row['_extensionusepurpose']) is int
                and type(row['_extensionscope']) is int and row['_extensionscope'] == 1
                and row['_masternode'] == '0:'+'0'*32, 'unclassified registry master/scope/type')
        envelope = decode_envelope(bytea(row['_extensionzippedinfo']))
        require(0 <= envelope['prior'] < row['_version'] <= 0x7fffffff, 'registry epoch is not bound')
        require(isinstance(row['_updatetime'], str) and re.fullmatch(
            r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?', row['_updatetime']), 'unknown registry date spelling')
        result[row['_extname']] = row
    require(set(result) == set(NAMES) and len({r['_idrref'] for r in rows}) == 3,
            'frozen registry identity census differs')
    require(all(result[name]['_extensionorder'] == i and result[name]['_extensionusepurpose'] == purpose
                for i,(name,purpose) in enumerate(zip(NAMES, PURPOSES, strict=True),1)), 'registry purpose/order differs')
    return result


def manifest_children(packed, profile):
    # This pinned cohort has exactly three top-level records and two mapping
    # entries per manifest. Never regenerate or reinterpret the opaque identity.
    plain = PHYS.inflate_complete(packed).decode('utf-8-sig').strip()
    root = HELPER.brace_tree(('{' + plain + '}').encode())
    require(isinstance(root,list) and len(root)==3, 'manifest framing differs')
    header, identity, mapping = root
    a = lambda value: ('atom', value)
    require(header == [a('0'), [a('216'), a('0'), [a(FORMATS[profile]), a('0')]]],
            'manifest profile/format differs')
    require(isinstance(identity,list) and len(identity)==3 and atom(identity[0])=='2', 'manifest identity differs')
    try:
        uid = uuid.UUID(atom(identity[1]))
        descriptor = base64.b64decode(''.join(atom(identity[2]).split()), validate=True)
    except (ValueError, TypeError) as error:
        raise RuntimeError('unsupported manifest identity') from error
    require(uid.int != 0 and descriptor, 'unbound captured manifest identity')
    require(isinstance(mapping,list) and len(mapping)==5 and atom(mapping[0])=='2', 'manifest mapping census differs')
    logical = mapping[1::2]
    try:
        require(all(isinstance(name,str) and str(uuid.UUID(name))==name for name in logical)
                and logical==sorted(set(logical)), 'manifest logical identities differ')
        hashes = [base64.b64decode(atom(value),validate=True) for value in mapping[2::2]]
    except (ValueError, TypeError) as error:
        raise RuntimeError('unsupported manifest mapping') from error
    require(all(len(value)==20 for value in hashes) and len(set(hashes))==2, 'manifest content census differs')
    return str(uid), {value.hex() for value in hashes}


def validate_graph(tables, profile, *, initial=True):
    require(profile in PROFILES and all(name in tables and not tables[name] for name in EMPTY_TABLES),
            'not the captured settled local extension scope')
    require(not any(row['filename'].lower()=='dynamicallyupdated' for row in tables.get('params',[])),
            'pending main dynamic marker')
    registry = registry_rows(tables['_extensionsinfo'])
    cas = {}
    for row in tables['configcas']:
        data = bytea(row['binarydata'])
        name = row['filename']
        require(set(row)==CAS_FIELDS and re.fullmatch(r'[0-9a-f]{40}',name) and name not in cas
                and type(row['partno']) is int and row['partno']==0
                and type(row['attributes']) is int and row['attributes']==0
                and type(row['datasize']) is int and row['datasize']==len(data)
                and hashlib.sha1(data).hexdigest()==name, 'captured CAS hash, length or framing differs')
        cas[name] = data
    require(len(cas)==9, 'captured CAS record census differs')
    seen = set()
    identities = set()
    for name in NAMES:
        row = registry[name]
        model = decode_envelope(bytea(row['_extensionzippedinfo']))
        root = model['root']
        require(root in cas and root not in seen, 'missing/aliased captured CAS root')
        uid, children = manifest_children(cas[root], profile)
        require(root not in children and not seen.intersection(children) and children <= set(cas),
                'incomplete or aliased captured CAS graph')
        # Every packed body is complete; native bytes remain unchanged.
        for child in children: PHYS.inflate_complete(cas[child])
        # The actual native envelope UUID and configinfo UUID are distinct
        # identities. Validate both original records, and bind the registry
        # to CAS by its actual active SHA-1 (not by guessing UUID equality).
        metadata = HELPER.brace_tree(model['metadata'].encode('utf-8'))
        require(isinstance(metadata,list) and len(metadata)==3 and metadata[0]=='#'
                and metadata[2]==[('atom','0')], 'unclassified captured registry metadata shape')
        try:
            metadata_id=uuid.UUID(atom(metadata[1]))
        except ValueError as error:
            raise RuntimeError('invalid captured registry metadata identity') from error
        # The envelope metadata is shared across the three native controls;
        # only the independently declared configinfo identities must differ.
        require(metadata_id.int and uid not in identities,'invalid captured extension identities')
        identities.add(uid)
        seen.update({root, *children})
        require(model['version']=='', 'unexpected captured extension version')
        if initial:
            selected = name == SELECTED
            require(row['_version']==(3 if selected else 2)
                    and model['prior']==(2 if selected else 1)
                    and model['active']==(not selected) and model['safe-mode'] is True
                    and model['unsafe-action-protection']==(not selected)
                    and model['profile']==(QUOTED if selected else '')
                    and row['_usedindistributedinfobase']==selected,
                    'captured initial property/epoch census differs')
    require(seen==set(cas),'unreachable captured CAS record')
    return {'registry_records':3,'cas_records':9,'all_hashes_and_graph_exact':True,
            'registry_sha256':digest(SQL.canonical(sorted(map(SQL.canonical,registry.values()))).encode()),
            'cas_sha256':digest(SQL.canonical(sorted(map(SQL.canonical,tables['configcas']))).encode())}


def project_row(row, field, value):
    """Pure expected postimage only. Never use this to seed or mutate SQL."""
    old = bytea(row['_extensionzippedinfo'])
    model = decode_envelope(old)
    require(type(row['_version']) is int and model['prior'] < row['_version'], 'unbound previous epoch')
    result = dict(row)
    updated = bytearray(old)
    if field == 'security-profile-name':
        require(isinstance(value,str) and not any(ord(c)<32 or 127<=ord(c)<=159 for c in value), 'invalid test profile')
        if value==model['profile']: return result
        if not value: encoded=b'\x81'
        elif value.isascii():
            raw=value.encode('ascii'); require(len(raw)<=255,'profile exceeds measured byte count')
            encoded=bytes([0x9a,len(raw)])+raw
        else:
            raw=value.encode('utf-16-le'); require(len(raw)//2<=255,'profile exceeds measured unit count')
            encoded=bytes([0x97,len(raw)//2])+raw
        updated[PROFILE:model['profile_end']]=encoded
    elif field == 'used-in-distributed-infobase':
        require(type(value) is bool,'invalid test flag')
        if row['_usedindistributedinfobase']==value: return result
        result['_usedindistributedinfobase']=value
    else:
        require(field in ('unsafe-action-protection','safe-mode','active') and type(value) is bool,
                'unmeasured property expectation')
        if model[field]==value: return result
        if field=='unsafe-action-protection': updated[PREFIX:PRIOR.start]=UNSAFE_HEADERS[value]
        elif field=='safe-mode': updated[SAFE]=MARKER[value]
        else: updated[-TRAILER]=MARKER[value]
    require(row['_version']<0x7fffffff,'epoch overflow')
    updated[PRIOR]=row['_version'].to_bytes(8,'big')
    result['_extensionzippedinfo']='\\x'+updated.hex()
    result['_version']=row['_version']+1
    result['_updatetime']=ZERO_DATE
    return result


def require_transition(before, after, field, value):
    old = registry_rows(before['tables']['_extensionsinfo'])
    new = registry_rows(after['tables']['_extensionsinfo'])
    expected = project_row(old[SELECTED],field,value)
    require(expected!=old[SELECTED], 'test property transition did not change')
    desired = dict(old); desired[SELECTED]=expected
    require(new==desired,'registry postimage differs from exact expectation')
    delta = SQL.differences(before,after)
    require(delta['catalog_equal'] and delta['tables_changed']==['_extensionsinfo'],
            'update changed unrelated rows/catalog/CAS')
    return {'property':field, 'version_before':old[SELECTED]['_version'],
            'version_after':expected['_version'], 'inner_prior_exact':True,
            'selected_sha256':digest(bytea(expected['_extensionzippedinfo'])), 'unrelated_exact':True}


def exact_snapshot(before, after):
    delta=SQL.differences(before,after)
    require(delta['catalog_equal'] and not delta['tables_changed'], 'no-op/refusal changed full SQL census')


def require_refusal(result, diagnostic):
    require(result.returncode!=0 and bool(diagnostic),'invalid property request was accepted')
    try:
        actual=result.stderr.decode('utf-8').rstrip('\r\n')
    except UnicodeDecodeError as error:
        raise RuntimeError('invalid refusal diagnostic encoding') from error
    require(actual==diagnostic,'refusal not bound to intended exact diagnostic')


def seed_difference(before, after, tables):
    delta=SQL.differences(before,after)
    require(delta['catalog_equal'] and set(delta['tables_changed'])==set(SEED_TABLES), 'seed changed outside the two owned graph relations')
    require(all(not before['tables'][name] for name in SEED_TABLES), 'seed targets were not empty')
    require(all(sorted(map(SQL.canonical,after['tables'][name]))==sorted(map(SQL.canonical,tables[name]))
                for name in SEED_TABLES), 'seed did not restore exact raw registry/CAS rows')


def require_pending_control(before, after, row):
    desired=copy.deepcopy(before)
    require(not desired['tables']['_extensionsinfongs'],'pre-existing next registry')
    desired['tables']['_extensionsinfongs']=[row]
    exact_snapshot(desired,after)


def require_missing_control(before, after, name):
    require(re.fullmatch(r'[0-9a-f]{40}',name),'unbound missing-CAS control')
    desired=copy.deepcopy(before)
    rows=desired['tables']['configcas']
    require(len([row for row in rows if row['filename']==name])==1,'missing-CAS control is ambiguous')
    desired['tables']['configcas']=[row for row in rows if row['filename']!=name]
    exact_snapshot(desired,after)


def read_oracle(profile):
    require(profile in PROFILES,'unknown oracle profile')
    root=PHYS.contained_directory(ORACLE,OWN.path_identity(LAB))
    folder=PHYS.contained_directory(ORACLE/('pg-'+profile),root)
    def read(path,parent):
        identity=OWN.path_identity(path)
        require(identity[0].parent==parent[0] and OWN.path_identity(path.parent)==parent,'frozen receipt escaped owner')
        return path.read_bytes()
    index_data=read(ORACLE/'run-index.json',root)
    require(digest(index_data)==INDEX_SHA,'frozen SQL index differs')
    index=SQL.read_json(index_data.decode('utf-8'))
    matches=[row for row in index if row['backend']=='pg' and row['profile']==profile]
    require(len(matches)==1 and matches[0]['success'] is True and matches[0]['cleanup'] is True,'unsealed frozen SQL control')
    manifest_bytes=read(folder[0]/'manifest.json',folder)
    require(digest(manifest_bytes)==matches[0]['manifest_sha256'],'frozen SQL control receipt differs')
    manifest=SQL.read_json(manifest_bytes.decode('utf-8'))
    require(manifest['profile']==profile and manifest['backend']=='pg' and manifest['cleanup'] is True and manifest['success'] is True,
            'frozen receipt identity/state differs')
    def step_bytes(label):
        steps=[step for step in manifest['steps'] if step['label']==label]
        require(len(steps)==1 and steps[0]['rc']==0,'missing successful frozen step')
        data=read(folder[0]/(label+'.stdout'),folder)
        error=read(folder[0]/(label+'.stderr'),folder)
        require(digest(data)==steps[0]['stdout'] and digest(error)==steps[0]['stderr'] and not error,
                'frozen step bytes differ')
        return data
    raw=step_bytes('populated-before-snapshot')
    text=raw.decode('utf-8').strip()
    require(digest(text.encode('utf-8'))==manifest['snapshots']['populated-before'],'frozen complete row census hash differs')
    tables=parse_snapshot(text)
    witness=step_bytes('registry-rows')
    require(sorted(map(SQL.canonical,tables['_extensionsinfo']))==sorted(SQL.canonical(SQL.read_json(line))
            for line in witness.decode('utf-8').splitlines()), 'independent frozen registry rows differ')
    proof=validate_graph(tables,profile)
    PHYS.settled_schema({'tables':tables})
    proof.update(index_sha256=INDEX_SHA,manifest_sha256=digest(manifest_bytes),snapshot_sha256=digest(raw))
    return {'tables':{name:tables[name] for name in (*SEED_TABLES,*EMPTY_TABLES)},'proof':proof,
            'info':step_bytes('info-patch'),'list':step_bytes('populated-list'),
            'peer':step_bytes('info-addon'),'update':step_bytes('flags')}


def update_query(data, field, value):
    """Change only the selected printed field in the already bound native text."""
    text=data.decode('utf-8')
    pattern=r'(?m)^name[ \t]*:[ \t]*"'+re.escape(SELECTED)+r'"[^\r\n]*'
    matches=list(re.finditer(pattern,text))
    require(len(matches)==1,'selected query block missing or ambiguous')
    start=matches[0].start()
    following=re.search(r'(?m)^name[ \t]*:',text[matches[0].end():])
    end=matches[0].end()+following.start() if following else len(text)
    block=text[start:end]
    line=re.compile(r'(?m)^('+re.escape(field)+r'[ \t]*:[ \t]*)[^\r\n]*')
    require(len(list(line.finditer(block)))==1,'selected printed field missing or ambiguous')
    printed=('yes' if value else 'no') if type(value) is bool else ('"'+value.replace('"','""')+'"' if value else '')
    return (text[:start]+line.sub(lambda match:match[1]+printed,block)+text[end:]).encode('utf-8')


def insert_rows_sql(table, rows):
    require(table in (*SEED_TABLES,'_extensionsinfongs') and rows,'unbound captured insert table')
    fields=CAS_FIELDS if table=='configcas' else REGISTRY_FIELDS
    require(all(set(row)==fields for row in rows),'captured insert row census differs')
    # ASCII-only JSON escapes, fixed relation names, standard-conforming SQL
    # literals; insert_transaction binds that setting in the inserting session.
    literal=json.dumps(rows,ensure_ascii=True,separators=(',',':')).replace("'","''")
    return f"INSERT INTO public.{table} SELECT (r).* FROM json_populate_recordset(NULL::public.{table}, '{literal}'::json) AS r;"


def insert_transaction(*statements):
    require(statements and all(statement.endswith(';') for statement in statements),'incomplete owned insert transaction')
    return ("BEGIN; DO $$ BEGIN IF current_setting('standard_conforming_strings') <> 'on' "
            "THEN RAISE EXCEPTION 'unexpected SQL literal policy'; END IF; END $$; "
            +' '.join(statements)+' COMMIT;')


class Case(PHYS.Case):
    def __init__(self,args,root,root_identity,profile,witness,peak):
        super().__init__(args,root,root_identity,'postgres',profile,witness['proof'],peak)
        self.witness=witness
        self.receipt['scope']='own-pg-extension-property-update'

    def capture(self,label):
        require(re.fullmatch(r'[a-z0-9-]+',label),'unbound snapshot label')
        path=self.run/(label+'.snapshot.json')
        temp=path.with_suffix('.tmp')
        for target,suffix in ((path,'snapshot-cleanup'),(temp,'snapshot-temp-cleanup')):
            if not PHYS.absent(target):
                self.receipt.setdefault('cycle_cleanup',{})[label+'-'+suffix]={
                    'path':str(target),'status':'blocked','error':'snapshot target existed before capture; retained'}
                self.record()
                raise RuntimeError('snapshot target already exists')
        try:
            return self.capture_snapshot(label)
        except BaseException as error:
            self.receipt.setdefault('capture_errors',{})[label]=str(error) or type(error).__name__
            raise
        finally:
            self.cleanup_snapshot(label,path,temp)

    def cleanup_snapshot(self,label,path,temp):
        # SQL.save may stop after writing its exact temporary file or after
        # publishing the snapshot but before recording its hash. Remove only
        # these two names reserved by this capture, including on postcheck
        # failure/cancellation. Hash the actual inventoried file first.
        blocked=[]
        interrupted=None
        for target,cleanup_label in ((path,label+'-snapshot-cleanup'),(temp,label+'-snapshot-temp-cleanup')):
            try:
                if not PHYS.absent(target):
                    self.clean_owned(cleanup_label,target,source=True)
                    require(PHYS.absent(target),'snapshot still exists after cleanup')
            except (Exception,KeyboardInterrupt) as error:
                # clean_owned normally records the exact inventory and block.
                # A refusal before inventory must also prevent a later broad
                # cleanup attempt, without claiming unproved file custody.
                entry=self.receipt.setdefault('cycle_cleanup',{}).setdefault(cleanup_label,{'path':str(target)})
                entry.update(status='blocked',error=str(error))
                if target==path and label in self.receipt.get('snapshots',{}):
                    entry['snapshot_sha256']=self.receipt['snapshots'][label]
                if not entry.get('evidence_hashes'):
                    entry['evidence_status']='inventory/hash unavailable; exact path retained'
                self.receipt['success']=False
                blocked.append(cleanup_label)
                if isinstance(error,KeyboardInterrupt): interrupted=error
        self.record()
        if interrupted is not None: raise interrupted
        require(not blocked,'owned snapshot cleanup blocked: '+', '.join(blocked))

    def capture_snapshot(self,label):
        # OwnCase.capture enforces an *empty* extension registry for structural
        # main-configuration runs. This separate test explicitly owns a populated
        # registry and keeps its actual complete row census, never relaxes product admission.
        result=self.snapshot(label,self.own_db)
        # Beyond the shared column/index census, retain all public relation
        # identities and admission-related metadata (without changing it).
        facts=json.loads(self.pg(label+'-scope-catalog',self.own_db.name,
            "SELECT coalesce(json_agg(json_build_object('name',c.relname,'oid',c.oid::text,"
            "'kind',c.relkind,'rls',c.relrowsecurity,'force_rls',c.relforcerowsecurity,"
            "'owner',c.relowner::text,'tablespace',c.reltablespace::text,'persistence',c.relpersistence,"
            "'inherits',EXISTS(SELECT FROM pg_inherits i WHERE i.inhrelid=c.oid OR i.inhparent=c.oid),"
            "'triggers',(SELECT count(*) FROM pg_trigger t WHERE t.tgrelid=c.oid AND NOT t.tgisinternal AND t.tgenabled<>'D'),"
            "'rules',(SELECT count(*) FROM pg_rewrite r WHERE r.ev_class=c.oid AND r.ev_enabled<>'D')) ORDER BY c.relname),'[]'::json) "
            "FROM pg_class c WHERE c.relnamespace='public'::regnamespace;",hash_only=True))
        require(isinstance(facts,list) and len({r['name'] for r in facts})==len(facts),'ambiguous scope catalog')
        result['catalog']['scope']=facts
        self.receipt[label+'_scope_catalog_sha256']=digest(SQL.canonical(facts).encode())
        self.receipt[label+'_security']=SQL.no_assigned_users(result)
        self.record()
        return result

    def invoke(self,label,verb,*flags,accepted=(0,)):
        return self.config(label,self.own_db,'config','extension',verb,*flags,accepted=accepted)

    def query(self,label,info,list_text):
        for verb,output,flags in (('info',info,('--name='+SELECTED,)), ('list',list_text,())):
            actual=self.invoke(label+'-'+verb,verb,*flags)
            require(actual.stdout==output and not actual.stderr,'extension query output differs')

    def update(self,label,field,value,before):
        arg=('yes' if value else 'no') if type(value) is bool else value
        result=self.invoke(label,'update','--name='+SELECTED,'--'+field+'='+arg)
        require(result.stdout==self.witness['update'] and not result.stderr,'extension update output differs')
        after=self.capture(label+'-after')
        self.receipt[label+'-proof']=require_transition(before,after,field,value)
        validate_graph(after['tables'],self.profile,initial=False)
        self.record()
        return after

    def refuse(self,label,before,*flags,diagnostic):
        result=self.invoke(label,'update',*flags,accepted=None)
        require_refusal(result,diagnostic)
        exact_snapshot(before,self.capture(label+'-after'))
        self.receipt[label+'-proof']={'refused':True,'exact_diagnostic':diagnostic,'full_census_exact':True}
        self.record()

    def seed(self,initial):
        tables=self.witness['tables']
        validate_graph(tables,self.profile)
        require(all(not initial['tables'][name] for name in (*EMPTY_TABLES,*SEED_TABLES)),
                'owned initializer is not an empty settled graph')
        PHYS.settled_schema(initial)
        scope={row['name']:row for row in initial['catalog']['scope']}
        for table in (*SEED_TABLES,'_extensionsinfongs'):
            fact=scope[table]
            require(fact['kind']=='r' and not fact['rls'] and not fact['force_rls'] and not fact['inherits']
                    and fact['triggers']==fact['rules']==0,'unclassified owned seed relation')
            fields=CAS_FIELDS if table=='configcas' else REGISTRY_FIELDS
            columns={row['column_name'] for row in initial['catalog']['columns'] if row['table_name']==table}
            require(columns==fields,'unbound owned seed column census')
        self.custody('seed-custody',self.own_db)
        # Entire raw graph inserted in one transaction into the fresh owned
        # empty relations. No update to any envelope/epoch or core table.
        sql=insert_transaction('LOCK TABLE public.configcas,public._extensionsinfo IN ACCESS EXCLUSIVE MODE;',
             "DO $$ BEGIN IF EXISTS(SELECT 1 FROM ONLY public.configcas) OR EXISTS(SELECT 1 FROM ONLY public._extensionsinfo) "
             "THEN RAISE EXCEPTION 'seed target not empty'; END IF; END $$;",
             *(insert_rows_sql(name,tables[name]) for name in SEED_TABLES))
        self.pg('seed-graph',self.own_db.name,sql,hash_only=True)
        seeded=self.capture('seeded')
        seed_difference(initial,seeded,tables)
        self.receipt['seed_proof']=validate_graph(seeded['tables'],self.profile)
        self.record()
        return seeded

    def negative_graph_controls(self,current):
        row=registry_rows(current['tables']['_extensionsinfo'])[SELECTED]
        identity=bytea(row['_idrref']).hex()
        self.custody('next-control-custody',self.own_db)
        require(not current['tables']['_extensionsinfongs'],'pre-existing next registry')
        self.pg('next-control-insert',self.own_db.name,insert_transaction(insert_rows_sql('_extensionsinfongs',[row])),hash_only=True)
        try:
            next_state=self.capture('next-control-before')
            require_pending_control(current,next_state,row)
            self.refuse('refuse-next',next_state,'--name='+SELECTED,'--active=no',
                        diagnostic=ROLLED_BACK+'unclassified pending extension/main generation or PostgreSQL date offset')
        finally:
            self.custody('next-control-restore-custody',self.own_db)
            count=self.pg('next-control-remove',self.own_db.name,
                f"WITH removed AS (DELETE FROM ONLY public._extensionsinfongs WHERE _idrref=decode('{identity}','hex') RETURNING 1) SELECT count(*) FROM removed;")
            require(count=='1','next control restore row census differs')
            exact_snapshot(current,self.capture('next-control-restored'))
        root=decode_envelope(bytea(row['_extensionzippedinfo']))['root']
        rows=[entry for entry in current['tables']['configcas'] if entry['filename']==root]
        require(len(rows)==1 and rows[0]['partno']==0,'unbound missing-CAS source row')
        self.custody('missing-control-custody',self.own_db)
        count=self.pg('missing-control-remove',self.own_db.name,
            f"WITH removed AS (DELETE FROM ONLY public.configcas WHERE filename='{root}' AND partno=0 RETURNING 1) SELECT count(*) FROM removed;")
        require(count=='1','missing-CAS control row census differs')
        try:
            missing=self.capture('missing-control-before')
            require_missing_control(current,missing,root)
            self.refuse('refuse-missing-cas',missing,'--name='+SELECTED,'--active=no',
                        diagnostic=ROLLED_BACK+'active extension CAS row is missing')
        finally:
            self.custody('missing-control-restore-custody',self.own_db)
            # Exact original captured row, not an encoded/rebuilt CAS payload.
            self.pg('missing-control-insert',self.own_db.name,insert_transaction(insert_rows_sql('configcas',rows)),hash_only=True)
            exact_snapshot(current,self.capture('missing-control-restored'))
        self.receipt['graph_controls_exact_restored']=True
        self.record()

    def run_case(self):
        require(self.profile in PROFILES and self.backend=='postgres','unbound extension profile/backend')
        self.create(self.own_db)
        self.config('create',self.own_db,'create','--create-database','--locale=ru_RU')
        current=self.seed(self.capture('initial'))
        info,list_text=self.witness['info'],self.witness['list']
        self.query('baseline',info,list_text)
        peer=self.invoke('baseline-peer','info','--name='+NAMES[1])
        require(peer.stdout==self.witness['peer'] and not peer.stderr,'untouched peer query differs')
        exact_snapshot(current,self.capture('baseline-query-after'))
        for index,(field,value) in enumerate(STEPS,1):
            current=self.update('change-'+str(index),field,value,current)
            info,list_text=update_query(info,field,value),update_query(list_text,field,value)
            self.query('change-'+str(index),info,list_text)
            exact_snapshot(current,self.capture('change-'+str(index)+'-query-after'))
        require(registry_rows(current['tables']['_extensionsinfo'])[SELECTED]['_version']==9,'six-step epoch differs')
        # Own-only clear/repeat (native SQL repeat/clear is not measured).
        current=self.update('clear-profile','security-profile-name','',current)
        info,list_text=update_query(info,'security-profile-name',''),update_query(list_text,'security-profile-name','')
        self.query('clear-profile',info,list_text)
        exact_snapshot(current,self.capture('clear-profile-query-after'))
        for label,option in (('repeat','--security-profile-name='),('same-scope','--scope=infobase')):
            result=self.invoke(label,'update','--name='+SELECTED,option)
            require(result.stdout==self.witness['update'] and not result.stderr,'no-op update receipt differs')
            exact_snapshot(current,self.capture(label+'-after'))
        for label,flags,diagnostic in ORDINARY_REFUSALS:
            self.refuse(label,current,*flags,diagnostic=diagnostic)
        self.negative_graph_controls(current)
        self.receipt.update(success=True,native_invocations=0,own_mutations=7,own_noops=2,
                            native_sql_same_stage_pair=False)
        self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',required=True,type=Path)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    parser.add_argument('--profile',action='append',choices=PROFILES)
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    args=parser.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    require(re.fullmatch(r'[0-9a-f]{40}',args.commit) and re.fullmatch(r'[0-9a-fA-F]{64}',args.binary_sha256),
            'complete commit and binary digests required')
    args.sqlcmd=None
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed candidate differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    profiles=args.profile or PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    witnesses={profile:read_oracle(profile) for profile in profiles}
    peak=3*SQL.GIB
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+peak
    print(json.dumps({'profiles':list(profiles),'native_invocations':0,'eligible':eligible,
                      'witnesses':{profile:w['proof'] for profile,w in witnesses.items()}}),flush=True)
    if not args.execute: return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-extension-update-pg-'+uuid.uuid4().hex)
    root.mkdir()
    identity=OWN.path_identity(root)
    require(identity[0].parent==OWN.path_identity(LAB)[0],'run escaped lab root')
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),
              'custody_runner_sha256':HELPER.sha(Path(PHYS.__file__)),'native_invocations':0,'complete':False,
              'reserve_bytes':SQL.RESERVE,'peak_bytes':peak,'cases':[]}
    print(root,flush=True)
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        entry={'backend':'postgres','profile':profile,'success':False,'free_before_case':shutil.disk_usage(LAB).free}
        manifest['cases'].append(entry); SQL.save(root/'manifest.json',manifest)
        case=None; cleanup_ok=False; interrupted=False
        try:
            require(entry['free_before_case']>=SQL.RESERVE+peak,'next case exceeds reserve')
            case=Case(args,root,identity,profile,witnesses[profile],peak)
            entry.update(owned_targets=case.receipt['owned_targets'],case_path=str(case.run))
            SQL.save(root/'manifest.json',manifest)
            case.prepare(); case.run_case()
        except (Exception,KeyboardInterrupt) as error:
            interrupted=isinstance(error,KeyboardInterrupt)
            entry['error']=str(error) or type(error).__name__
            if case is not None:
                case.receipt.update(success=False,error=entry['error'])
                if case.prepared: case.record()
        finally:
            try:
                if case is None:
                    entry['cleanup']={'status':'no resources created'}; cleanup_ok=True
                elif not case.prepared:
                    def persist_partial(receipt):
                        entry['cleanup']=receipt; SQL.save(root/'manifest.json',manifest)
                    cleanup_ok=case.cleanup_partial(persist_partial)
                else:
                    case.cleanup()
                    # Reverify immutable controls after every case including refusal/nonmutation.
                    require(read_oracle(profile)['proof']==witnesses[profile]['proof'],'frozen witness changed during replay')
                    entry.update(success=case.receipt.get('success',False),cleanup=case.receipt['cleanup'],
                                 receipt_sha256=HELPER.sha(case.run/'manifest.json'))
                    cleanup_ok=OWN.cleanup_complete(case.receipt)
            except Exception as error:
                entry.update(success=False,cleanup_error=str(error))
            entry['free_after_case']=shutil.disk_usage(LAB).free
            SQL.save(root/'manifest.json',manifest)
        if interrupted or not cleanup_ok or not entry['success']:
            print('case stopped; no retry',root/'manifest.json',flush=True)
            return 1
    manifest['complete']=True; SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0


if __name__=='__main__':
    raise SystemExit(main())
