"""Small own-only PostgreSQL Enum permutation, recovery and inverse control.

Uses the reviewed disposable SQL custody and source helpers. All databases
and temporary trees are removed per case, including on refusal. No native
configuration tools, other databases, or private configurations are used.
"""
import argparse
from decimal import Decimal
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
SPEC = importlib.util.spec_from_file_location('enum_custody', Path(__file__).with_name('own-generated-managed-form-sql.py'))
HELPER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HELPER)
OWN, SQL, LAB = HELPER.OWN, HELPER.SQL, HELPER.LAB
REPO, PROFILES = HELPER.REPO, HELPER.PROFILES
require, write_tree, source_tree = HELPER.require, HELPER.write_tree, HELPER.source_tree
ENUM = 'Enums/CovTemplate.xml'
XDTO = 'ea13a2c9-0c2f-40fa-b855-710387e3271d.si'
IDS = tuple(uuid.UUID(int=0xee0 + number) for number in (3, 1, 2))
ADDED_ID = uuid.UUID(int=0xee4)
PRIMARY_ENUM_ID = uuid.UUID(int=0xf000)
OTHER_ENUM_ID = uuid.UUID(int=0xf100)
OTHER_VALUE_ID = uuid.UUID(int=0xf110)
CONSTANT_NAMES = ('Simple','Union','Multiple','Keep','OtherType','Scalar')
CONSTANT_IDS = {name:uuid.UUID(int=0xf200+index*0x100) for index,name in enumerate(CONSTANT_NAMES)}


def reference(identity):
    data = identity.bytes
    return '\\x' + (data[8:] + data[6:8] + data[4:6] + data[:4]).hex()


def initial_source(profile):
    fixture = REPO / 'tests/fixtures/file-infobase' / ('empty-xml-8.3.27' if profile == PROFILES[0] else 'empty-xml-8.5.1')
    base = source_tree(fixture)
    root = HELPER.replace(base['Configuration.xml'], '</ChildObjects>', '<Enum>CovTemplate</Enum></ChildObjects>', 'configuration Enum')
    donor = REPO / f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native' / ENUM
    color = '<Color>pal:Red</Color>' if profile == PROFILES[1] else ''
    values = ''.join(f'<EnumValue uuid="{identity}"><Properties><Name>{name}</Name><Synonym/><Comment/>{color}</Properties></EnumValue>' for identity, name in zip(IDS, ('Third', 'First', 'Second'), strict=True))
    descriptor = HELPER.replace(donor.read_bytes(), '<ChildObjects/>', f'<ChildObjects>{values}</ChildObjects>', 'enum values')
    return {'Configuration.xml':root, ENUM:descriptor, **{name:data for name,data in base.items() if name.startswith('Languages/')}}


def cloned_descriptor(data, kind, old, new, identity):
    text = data.decode('utf-8-sig')
    match = re.search(r'<'+kind+r' uuid="([0-9a-f-]{36})">',text)
    require(match is not None,'descriptor identity absent')
    text = text.replace(match[1],str(identity)).replace(old,new)
    generated = re.findall(r'<xr:(?:TypeId|ValueId)>([0-9a-f-]{36})</xr:(?:TypeId|ValueId)>',text)
    require(len(generated)==len(set(generated)) and generated,'descriptor generated identities differ')
    for index,value in enumerate(generated):
        text = text.replace(value,str(uuid.UUID(int=identity.int+index+1)))
    return text.encode('utf8')


def reduction_source(profile):
    result = initial_source(profile)
    result[ENUM] = cloned_descriptor(result[ENUM],'Enum','CovTemplate','CovTemplate',PRIMARY_ENUM_ID)
    fixture = REPO / f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native'
    donor = (fixture/ENUM).read_bytes()
    other = cloned_descriptor(donor,'Enum','CovTemplate','OtherEnum',OTHER_ENUM_ID)
    color = '<Color>pal:Red</Color>' if profile == PROFILES[1] else ''
    value = f'<EnumValue uuid="{OTHER_VALUE_ID}"><Properties><Name>Other</Name><Synonym/><Comment/>{color}</Properties></EnumValue>'
    result['Enums/OtherEnum.xml'] = HELPER.replace(other,'<ChildObjects/>',f'<ChildObjects>{value}</ChildObjects>','other Enum')
    single = '<v8:Type>cfg:EnumRef.CovTemplate</v8:Type>'
    union = single+'<v8:Type>xs:boolean</v8:Type>'
    multiple = single+'<v8:Type>cfg:EnumRef.OtherEnum</v8:Type>'
    patterns = (single,union,multiple,single,multiple,union)
    donor = (fixture/'Constants/CovFlag.xml').read_bytes()
    for name,pattern in zip(CONSTANT_NAMES,patterns,strict=True):
        data = cloned_descriptor(donor,'Constant','CovFlag',name,CONSTANT_IDS[name])
        result[f'Constants/{name}.xml'] = HELPER.replace(data,'<v8:Type>xs:boolean</v8:Type>',pattern,'constant type')
    children = '<Enum>OtherEnum</Enum>'+''.join(f'<Constant>{name}</Constant>' for name in CONSTANT_NAMES)
    result['Configuration.xml'] = HELPER.replace(result['Configuration.xml'],'</ChildObjects>',children+'</ChildObjects>','reduction configuration')
    return result


def reduced(tree,replacement=False):
    data = tree[ENUM]
    blocks = list(re.finditer(rb'<EnumValue uuid="[^"]+">.*?</EnumValue>',data,re.S))
    require(len(blocks)==3 and all(str(identity).encode() in block.group() for identity,block in zip(IDS,blocks,strict=True)),'unexpected reduction members')
    gap = data[blocks[0].end():blocks[1].start()]
    result = dict(tree)
    members = [blocks[i].group() for i in (2,1)]
    if replacement:
        members.insert(1,blocks[0].group().replace(str(IDS[0]).encode(),str(ADDED_ID).encode()).replace(b'<Name>Third</Name>',b'<Name>Fourth</Name>'))
    result[ENUM] = data[:blocks[0].start()]+gap.join(members)+data[blocks[-1].end():]
    return result


def allocation(snapshot, identity, kind):
    names = SQL.param_plain(snapshot,'dbnames').decode('utf-8-sig')
    found = re.findall(r'\{\s*'+str(identity)+r'\s*,\s*"'+kind+r'"\s*,\s*([0-9]+)\s*\}',names,re.I)
    require(len(found)==1,'missing or ambiguous fixture allocation')
    return int(found[0])


def binary(value):
    require(re.fullmatch(r'\\x[0-9a-f]+',value) is not None,'invalid fixture binary value')
    return "decode('"+value[2:]+"','hex')"


def reorder(tree, addition=False):
    data = tree[ENUM]
    blocks = list(re.finditer(rb'<EnumValue uuid="[^"]+">.*?</EnumValue>', data, re.S))
    require(len(blocks) == 3, 'unexpected canonical Enum value count')
    gap = data[blocks[0].end():blocks[1].start()]
    require(gap == data[blocks[1].end():blocks[2].start()], 'nonuniform value separation')
    require(all(str(identity).encode() in block.group() for identity,block in zip(IDS,blocks,strict=True)), 'canonical value identities differ')
    result = dict(tree)
    members = [blocks[i].group() for i in (1,2,0)]
    if addition:
        members.insert(1, blocks[0].group().replace(str(IDS[0]).encode(),str(ADDED_ID).encode()).replace(b'<Name>Third</Name>',b'<Name>Fourth</Name>'))
        require(str(ADDED_ID).encode() in members[1] and b'<Name>Fourth</Name>' in members[1], 'invalid addition fixture')
    result[ENUM] = data[:blocks[0].start()] + gap.join(members) + data[blocks[-1].end():]
    return result


def target_ids(addition):
    return (IDS[1],ADDED_ID,IDS[2],IDS[0]) if addition else (IDS[1],IDS[2],IDS[0])


def target_identity_census(old, addition):
    expected = dict(old)
    if addition:
        _,parent,versioned = old['Enum.CovTemplate.EnumValue.Third']
        expected['Enum.CovTemplate.EnumValue.Fourth'] = (str(ADDED_ID),parent,versioned)
    return expected


def order_rows(snapshot):
    tables = [(name, rows) for name,rows in snapshot['tables'].items() if re.fullmatch(r'_enum[0-9]+', name)]
    require(len(tables) == 1, 'generated Enum relation census differs')
    name, rows = tables[0]
    result = []
    for row in rows:
        require(set(row) == {'_idrref','_enumorder'}, 'generated Enum columns differ')
        order = row['_enumorder']
        order = Decimal(order['$exact_decimal'] if isinstance(order,dict) else order)
        require(order == int(order), 'non-integral Enum ordinal')
        result.append((int(order),row['_idrref']))
    return name, sorted(result)


class Case(OWN.OwnCase):
    def capture(self, label):
        result = super().capture(label)
        # The receipt already hashes the exact snapshot; keep only compact
        # proofs, not multiple copies of the complete test database census.
        path = self.run / (label+'.snapshot.json')
        identity, details = OWN.scratch_inventory(path,self.case_identity)
        self.receipt.setdefault('discarded_snapshot_bytes',{})[label]=details['bytes']
        self.record()
        OWN.remove_verified_scratch(path,self.case_identity,identity)
        return result

    def exact(self, label, before, after):
        delta = SQL.differences(before,after)
        self.receipt[label] = delta
        self.record()
        require(delta['catalog_equal'] and not delta['tables_changed'], label+': exact snapshot differs')

    def check_order(self, label, snapshot, ids):
        name, actual = order_rows(snapshot)
        expected = list(enumerate(map(reference,ids)))
        self.receipt[label] = {'table':name,'rows':actual,'exact':actual==expected}
        self.record()
        require(actual==expected,label+': generated reference/ordinal differs')
        return name

    def recover(self, label, artifact, accepted=(0,)):
        db = self.own_db
        self.custody(label+'-custody',db)
        return self.call(label,[self.args.binary,'postgres-config-recover',artifact,'--db-server=127.0.0.1:'+SQL.PG_PORT,'--db-name='+db.name,'--db-user=postgres'],own=True,accepted=accepted)

    def update_ordinal(self, label, table, old, new):
        require(re.fullmatch(r'_enum[0-9]+',table) and (old,new) in ((0,10),(10,0)), 'unbound generated test row')
        count = self.pg(label,self.own_db.name,f'WITH changed AS (UPDATE public.{table} SET _enumorder={new} WHERE _enumorder={old} RETURNING 1) SELECT count(*) FROM changed;')
        require(count=='1','ordinal control did not affect exactly one generated row')

    def set_control_reference(self, label, added):
        value = "decode('"+reference(ADDED_ID)[2:]+"','hex')" if added else 'NULL'
        count = self.pg(label,self.own_db.name,f'WITH changed AS (UPDATE public.ibcmd817_enum_control SET rref={value} WHERE id=5 RETURNING 1) SELECT count(*) FROM changed;')
        require(count=='1','unrelated reference control did not match one row')

    def run_case(self):
        db = self.own_db
        authored = self.run/'initial-source'
        write_tree(authored,initial_source(self.profile))
        self.create(db)
        self.config('own-create',db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',authored)
        self.apply('initial-apply',self.capture('initial-staged'))
        self.pg('unrelated-control',db.name,'CREATE TABLE public.ibcmd817_enum_control(id integer PRIMARY KEY, rref bytea); INSERT INTO public.ibcmd817_enum_control VALUES(5,NULL);')
        before = self.capture('initial-applied')
        require(SQL.stage_empty(before),'initial stage not empty')
        table = self.check_order('initial-order',before,IDS)
        baseline = self.run/'initial-export'
        self.export('initial-export',baseline)
        original = source_tree(baseline)
        old_ids,_ = OWN.dump_info((baseline/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        updated = reorder(original,self.args.addition)
        target = self.run/'reordered-source'
        write_tree(target,updated)
        self.import_source('reordered-import',target)
        staged = self.capture('reordered-staged')
        self.stage_change('only-stage',before,staged)
        root = self.run/'candidate-data/config-apply-recovery'
        artifacts = set(root.iterdir())
        # On the old implementation this exact valid stage fails here, while
        # the inherited apply helper verifies the refusal preserved all rows.
        self.apply('reorder-apply',staged)
        new = set(root.iterdir())-artifacts
        require(len(new)==1 and next(iter(new)).is_dir(),'missing sealed reorder recovery artifact')
        artifact = next(iter(new))
        after = self.capture('reordered-applied')
        delta = SQL.differences(before,after)
        self.receipt['publication'] = delta
        require(delta['catalog_equal'] and delta['nonservice_tables_changed']==[table] and SQL.stage_empty(after),'reorder changed unrelated records/schema or left stage')
        self.check_order('reordered-order',after,target_ids(self.args.addition))
        require(SQL.dbnames_payloads(before)==SQL.dbnames_payloads(after),'reorder changed DBNames')
        require(all(SQL.param_plain(before,name)!=SQL.param_plain(after,name) for name in (SQL.REGISTRY,XDTO)), 'Registry/XDTO not both updated')
        output = self.run/'reordered-export'
        self.export('reordered-export',output)
        ids,_ = OWN.dump_info((output/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        require(source_tree(output)==updated and ids==target_identity_census(old_ids,self.args.addition),'reordered source or identity census differs')
        # Recovery with a drifted generated row must preserve the live DB.
        self.update_ordinal('drift-postimage',table,0,10)
        drift = self.capture('drift-postimage')
        require(self.recover('refuse-drifted-recovery',artifact,None).returncode!=0,'postimage drift admitted')
        self.exact('drifted-recovery-unchanged',drift,self.capture('drift-recovery-refused'))
        self.update_ordinal('restore-postimage',table,10,0)
        self.exact('recovery-postimage-restored',after,self.capture('clean-postimage'))
        if self.args.addition:
            self.set_control_reference('introduce-added-reference',True)
            drift=self.capture('referenced-addition')
            require(self.recover('refuse-referenced-addition',artifact,None).returncode!=0,'recovery deleted a subsequently referenced value')
            self.exact('referenced-recovery-unchanged',drift,self.capture('reference-refusal'))
            self.set_control_reference('remove-control-reference',False)
            self.exact('exact-unrelated-postimage-restored',after,self.capture('clean-reference-control'))
        # An altered artifact cannot downgrade the generated-row proof.
        altered = self.run/'invalid-recovery-artifact'
        shutil.copytree(artifact,altered)
        manifest = json.loads((altered/'manifest.json').read_text(encoding='utf8'))
        manifest['format'] = 'ibcmd-postgres-publication-recovery-v2'
        manifest.pop('enum_order',None)
        SQL.save(altered/'manifest.json',manifest)
        require(self.recover('refuse-unbound-recovery',altered,None).returncode!=0,'downgraded recovery admitted')
        self.exact('unbound-recovery-unchanged',after,self.capture('unbound-recovery-refused'))
        self.recover('recover-order',artifact)
        self.exact('complete-recovery',staged,self.capture('recovered-stage'))
        # Drift of the active generated preimage must be refused before a
        # fresh artifact or any publication write.
        self.update_ordinal('drift-active',table,0,10)
        drift = self.capture('drift-active')
        artifacts = set(root.iterdir())
        refused = self.config('refuse-stale-order',db,'config','apply','--dynamic=disable','--force',accepted=None)
        require(refused.returncode!=0 and set(root.iterdir())==artifacts,'stale preimage admitted or artifact created')
        self.exact('stale-apply-unchanged',drift,self.capture('stale-apply-refused'))
        self.update_ordinal('restore-active',table,10,0)
        self.exact('exact-preimage-restored',staged,self.capture('clean-active'))
        self.apply('reapply-order',staged)
        fresh = self.capture('reapplied')
        self.check_order('reapplied-order',fresh,target_ids(self.args.addition))
        self.apply('repeat-order',fresh)
        self.exact('repeat-noop',fresh,self.capture('repeat-snapshot'))
        if self.args.addition:
            self.receipt.update(success=True,source_identity_sha256=OWN.identity_digest(ids),native_invocations=0,scenario='addition')
            self.record()
            return
        self.import_source('inverse-import',baseline)
        pending = self.capture('inverse-staged')
        self.stage_change('inverse-only-stage',fresh,pending)
        self.apply('inverse-order',pending)
        inverse = self.capture('inverse-applied')
        self.check_order('inverse-order',inverse,IDS)
        require(SQL.differences(before,inverse)['catalog_equal'] and not SQL.differences(before,inverse)['nonservice_tables_changed'],'inverse changed nonservice state')
        require(all(SQL.param_plain(before,name)==SQL.param_plain(inverse,name) for name in (SQL.REGISTRY,XDTO)) and SQL.dbnames_payloads(before)==SQL.dbnames_payloads(inverse),'inverse cache/DBNames differs')
        final = self.run/'inverse-export'
        self.export('inverse-export',final)
        ids,_ = OWN.dump_info((final/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        require(source_tree(final)==original and ids==old_ids,'inverse source/identity census differs')
        self.receipt.update(success=True,source_identity_sha256=OWN.identity_digest(ids),stage_empty=SQL.stage_empty(inverse),native_invocations=0)
        require(self.receipt['stage_empty'],'inverse stage not empty')
        self.record()


class ReductionCase(Case):
    def update_constant(self,label,table,values):
        require(re.fullmatch(r'_const[0-9]+',table) and values,'unbound fixture constant')
        require(all(re.fullmatch(r'_fld[0-9]+(?:_?[a-z]+)?',column) for column in values),'unbound fixture column')
        assignments = ','.join(f'{column}={binary(value) if isinstance(value,str) else str(value).lower()}' for column,value in values.items())
        count = self.pg(label,self.own_db.name,f'WITH changed AS (UPDATE public.{table} SET {assignments} RETURNING 1) SELECT count(*) FROM changed;')
        require(count=='1','constant seeding did not affect exactly one row')

    def physical(self,label,tables):
        require(tables and all(re.fullmatch(r'_(?:const|enum)[0-9]+',table) for table in tables),'unbound fixture table')
        results = {}
        for table in sorted(tables):
            results[table] = self.pg(label+'-'+table,self.own_db.name,f"SELECT json_build_object('oid',c.oid::text,'filenode',c.relfilenode::text,'rows',(SELECT json_agg(json_build_object('data',row_to_json(t),'xmin',t.xmin::text,'ctid',t.ctid::text)) FROM public.{table} t)) FROM pg_class c WHERE c.oid='public.{table}'::regclass;",hash_only=True)
        return results

    def run_case(self):
        db = self.own_db
        authored = self.run/'initial-source'
        write_tree(authored,reduction_source(self.profile))
        self.create(db)
        self.config('own-create',db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',authored)
        self.apply('initial-apply',self.capture('initial-staged'))
        initial = self.capture('initial-applied')
        enum = allocation(initial,PRIMARY_ENUM_ID,'Enum')
        other = allocation(initial,OTHER_ENUM_ID,'Enum')
        enum_table = f'_enum{enum}'
        tables = {name:f'_const{allocation(initial,identity,"Const")}' for name,identity in CONSTANT_IDS.items()}
        expected = {}
        control_columns = {}
        changed = {'Simple','Union','Multiple'} if not self.args.reduction_without_matches else set()
        for name,table in tables.items():
            rows = initial['tables'][table]
            require(len(rows)==1,'constant fixture must have exactly one initialized row')
            row = dict(rows[0])
            updates = {}
            for column in row:
                if column.endswith('_type'):
                    updates[column] = '\\x02' if name=='Scalar' else '\\x07'
                elif column.endswith('rtref'):
                    updates[column] = '\\x'+(other if name=='OtherType' else enum).to_bytes(4,'big').hex()
                elif column.endswith('rref'):
                    value = OTHER_VALUE_ID if name=='OtherType' else (uuid.UUID(int=0) if name=='Scalar' else (IDS[1] if name=='Keep' or self.args.reduction_without_matches else IDS[0]))
                    updates[column] = reference(value)
                elif column.endswith('_l') and name=='Scalar':
                    updates[column] = True
                if name=='Union' and column.endswith('_l'):
                    control_columns['Union'] = column
            self.update_constant('seed-'+name,table,updates)
            row.update(updates)
            if name in changed:
                for column in row:
                    if column.endswith('_type'):
                        row[column] = '\\x01'
                    elif column.endswith('rtref'):
                        row[column] = '\\x'+'00'*4
                    elif column.endswith('rref'):
                        row[column] = '\\x'+'00'*16
            expected[table] = [row]
        require('Union' in control_columns,'missing union scalar control')
        before = self.capture('populated-before')
        physical_before = self.physical('physical-before',list(tables.values()))
        baseline = self.run/'initial-export'
        self.export('initial-export',baseline)
        original = source_tree(baseline)
        old_ids,_ = OWN.dump_info((baseline/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        updated = reduced(original,self.args.reduction_without_matches)
        target = self.run/'reduced-source'
        write_tree(target,updated)
        self.import_source('reduced-import',target)
        staged = self.capture('reduced-staged')
        self.stage_change('only-stage',before,staged)
        root = self.run/'candidate-data/config-apply-recovery'
        artifacts = set(root.iterdir())
        self.apply('reduction-apply',staged)
        new = set(root.iterdir())-artifacts
        require(len(new)==1 and next(iter(new)).is_dir(),'missing sealed reduction recovery artifact')
        artifact = next(iter(new))
        after = self.capture('reduced-applied')
        delta = SQL.differences(before,after)
        expected_changed = {enum_table}|{tables[name] for name in changed}
        require(delta['catalog_equal'] and set(delta['nonservice_tables_changed'])==expected_changed and SQL.stage_empty(after),'unexpected reduction table, schema or stage changes')
        require(all(after['tables'][table]==rows for table,rows in expected.items()),'typed reference conversion differs')
        actual_order = sorted((int(Decimal(row['_enumorder']['$exact_decimal'] if isinstance(row['_enumorder'],dict) else row['_enumorder'])),row['_idrref']) for row in after['tables'][enum_table])
        target_order = (IDS[2],ADDED_ID,IDS[1]) if self.args.reduction_without_matches else (IDS[2],IDS[1])
        require(actual_order==list(enumerate(map(reference,target_order))),'reduced generated order differs')
        require(SQL.dbnames_payloads(before)==SQL.dbnames_payloads(after),'reduction changed DBNames')
        require(all(SQL.param_plain(before,name)!=SQL.param_plain(after,name) for name in (SQL.REGISTRY,XDTO)),'reduction did not update Registry/XDTO')
        physical_after = self.physical('physical-after',list(tables.values()))
        require(all((physical_after[table]!=physical_before[table])==(name in changed) for name,table in tables.items()),'unrelated physical rows changed or affected generation unchanged')
        output = self.run/'reduced-export'
        self.export('reduced-export',output)
        ids,_ = OWN.dump_info((output/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        _,parent,versioned = old_ids.pop('Enum.CovTemplate.EnumValue.Third')
        if self.args.reduction_without_matches:
            old_ids['Enum.CovTemplate.EnumValue.Fourth'] = (str(ADDED_ID),parent,versioned)
        require(source_tree(output)==updated and ids==old_ids,'reduced source or identity census differs')
        # Altered recovery cannot drop the reduction proof or resident generation.
        invalid = self.run/'invalid-recovery-artifact'
        shutil.copytree(artifact,invalid)
        manifest = json.loads((invalid/'manifest.json').read_text(encoding='utf8'))
        manifest['format'] = 'ibcmd-postgres-retained-enum-order-recovery-v1'
        manifest.pop('populated',None)
        SQL.save(invalid/'manifest.json',manifest)
        require(self.recover('refuse-downgrade',invalid,None).returncode!=0,'downgraded reduction recovery admitted')
        self.exact('downgrade-unchanged',after,self.capture('downgrade-refused'))
        self.recover('recover-reduction',artifact)
        self.exact('complete-recovery',staged,self.capture('recovered-stage'))
        require(self.physical('physical-recovered',list(tables.values()))==physical_before,'original dependent catalog/MVCC generation not restored')
        if changed:
            self.update_constant('seed-invalid-inactive-component',tables['Union'],{control_columns['Union']:True})
            invalid_stage = self.capture('inactive-invalid-stage')
            artifacts = set(root.iterdir())
            failed = self.config('refuse-invalid-inactive',db,'config','apply','--dynamic=disable','--force',accepted=None)
            require(failed.returncode!=0 and set(root.iterdir())==artifacts,'invalid reference union admitted or durable artifact created')
            self.exact('invalid-inactive-unchanged',invalid_stage,self.capture('inactive-refused'))
            self.update_constant('restore-inactive-component',tables['Union'],{control_columns['Union']:False})
            self.exact('preimage-values-restored',staged,self.capture('clean-restored-stage'))
        artifacts = set(root.iterdir())
        self.apply('reapply-reduction',staged)
        fresh = self.capture('reapplied')
        self.apply('repeat-reduction',fresh)
        self.exact('repeat-noop',fresh,self.capture('repeat-snapshot'))
        if changed:
            new = set(root.iterdir())-artifacts
            require(len(new)==1,'unexpected reapply artifact census')
            self.update_constant('later-data-write',tables['Union'],{control_columns['Union']:True})
            drift=self.capture('later-data')
            require(self.recover('refuse-later-data',next(iter(new)),None).returncode!=0,'recovery overwrote later dependent data')
            self.exact('later-data-preserved',drift,self.capture('later-data-refused'))
            self.call('finalize-retained-generation',[self.args.binary,'postgres-config-finalize',next(iter(new)),'--db-server=127.0.0.1:'+SQL.PG_PORT,'--db-name='+db.name,'--db-user=postgres'],own=True)
            self.exact('finalization-preserves-current',drift,self.capture('finalized'))
        self.receipt.update(success=True,scenario='reduction-without-matches' if not changed else 'reduction',converted_tables=len(changed),publication=delta,native_invocations=0)
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--profile',action='append',choices=PROFILES)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--addition',action='store_true')
    mode.add_argument('--reduction',action='store_true')
    mode.add_argument('--reduction-without-matches',action='store_true')
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    args = parser.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned Windows laboratory required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed binary hash differs')
    env={key:value for key,value in os.environ.items() if not key.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build identity differs')
    pin=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pin)==4 and pin[:2]==['160000','commit'],'fixture pin unavailable')
    require(subprocess.check_output(['git','-C',str(REPO/'tests/fixtures/1c-fixtures'),'rev-parse','HEAD'],text=True,timeout=30).strip()==pin[2],'fixture checkout differs')
    profiles=args.profile or PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    args.native27=args.native85=args.binary
    args.sqlcmd=None
    require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    reduction = args.reduction or args.reduction_without_matches
    plans={profile:HELPER.hashes((reduction_source if reduction else initial_source)(profile)) for profile in profiles}
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+3*SQL.GIB
    print(json.dumps({'native_invocations':0,'profiles':profiles,'fixture_commit':pin[2],'eligible':eligible,'execute':args.execute}),flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible,'owned target confirmation and disk reserve required')
    root=LAB/('own-enum-order-sql-'+uuid.uuid4().hex)
    root.mkdir()
    scenario='reduction-without-matches' if args.reduction_without_matches else ('reduction' if args.reduction else ('addition' if args.addition else 'permutation'))
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),'fixture_commit':pin[2],'native_invocations':0,'scenario':scenario,'complete':False,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    print(root,flush=True)
    for profile in profiles:
        case=(ReductionCase if reduction else Case)(args,root,'postgres',(profile,scenario,REPO,REPO,{'source':plans[profile]},{'source':plans[profile]},None))
        try:
            case.run_case()
        except Exception as error:
            case.receipt.update(success=False,error=str(error));case.record()
        finally:
            case.cleanup()
        manifest['cases'].append({'profile':profile,'success':case.receipt.get('success',False),'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],'receipt_sha256':HELPER.sha(case.run/'manifest.json')})
        SQL.save(root/'manifest.json',manifest)
        if not OWN.cleanup_complete(case.receipt):
            print('cleanup not verified; stopping further cases',root/'manifest.json',flush=True)
            return 1
    manifest['complete']=True
    SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
