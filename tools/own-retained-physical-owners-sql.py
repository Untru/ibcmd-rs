"""Own-only retained physical owner live matrix (#817).

One disposable database per backend/profile. Use public clean-room sources,
actual populated application relations, independently staged owner membership,
exact recovery, and custody/cleanup helpers from the retained reference runner.
Dry-run by default. No native platform process and no private source trees.
"""
import argparse
import base64
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'retained_owners', Path(__file__).with_name('own-retained-reference-owners-sql.py'))
OWNER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OWNER)
REF, PG, OWN, SQL, LAB, HELPER, REPO = (
    OWNER.REF, OWNER.PG, OWNER.OWN, OWNER.SQL, OWNER.LAB, OWNER.HELPER, OWNER.REPO)
require = REF.require

OWNERS = (
    ('ChartOfCharacteristicTypes', 'ChartsOfCharacteristicTypes', 'CovTemplate', 'Chrc'),
    ('ChartOfAccounts', 'ChartsOfAccounts', 'CovTemplate', 'Acc'),
    ('ChartOfCalculationTypes', 'ChartsOfCalculationTypes', 'CovTemplate', 'CKinds'),
    ('BusinessProcess', 'BusinessProcesses', 'CovTemplate', 'BPr'),
    ('Task', 'Tasks', 'CovTask', 'Task'),
)
ATTRIBUTES = tuple(('OwnerReference', uuid.UUID(int=0x87503101+i)) for i in range(len(OWNERS)))
ANCHOR = ('RetainedReference', uuid.UUID(int=0x87503110))
RELATION = re.compile(r'_(?:reference|chrc|acc|ckinds|ckindsdn|bpr|bprpoints|task)\d+(?:_(?:leadingck|displacedck))?', re.I)
FIELD = re.compile(r'_[a-z][a-z0-9_]*', re.I)
DONOR_ID = '70c725c6-f28c-5078-aa6a-9abe0eac6aae'
TARGET = 'CatalogRef.CovTemplate'
EMPTY_REFERENCE = bytes(16)


def path_for(owner):
    return f'{owner[1]}/{owner[2]}.xml'


def public_tree(fixtures, profile):
    return fixtures/'coverage'/profile/'combined/native'


def initial_source(fixtures, profile):
    require(profile in REF.PROFILES, 'unknown exact platform profile')
    scaffold = REPO/'tests/fixtures/file-infobase'/(
        'empty-xml-8.3.27' if profile == REF.PROFILES[0] else 'empty-xml-8.5.1')
    result = REF.source_tree(scaffold)
    public = public_tree(fixtures, profile)
    members = [('Catalog', 'Catalogs', 'CovTemplate', 'Reference'), *OWNERS]
    for owner in members:
        path = path_for(owner)
        descriptor = (public/path).read_bytes()
        require(descriptor.count(b'<ChildObjects/>') == 1, 'unexpected public owner children')
        if owner[0] == 'ChartOfCalculationTypes':
            descriptor = HELPER.replace(descriptor, '<ActionPeriodUse>false</ActionPeriodUse>',
                                        '<ActionPeriodUse>true</ActionPeriodUse>', 'calculation action shape')
        result[path] = descriptor
    children = ''.join(f'<{kind}>{name}</{kind}>' for kind, _, name, _ in members)
    result['Configuration.xml'] = HELPER.replace(
        result['Configuration.xml'], '</ChildObjects>', children+'</ChildObjects>', 'owner membership')
    return result


def add_field(fixtures, profile, source, owner, attribute):
    name, identity = attribute
    require(re.fullmatch(r'[A-Za-z][A-Za-z0-9]+', name) and isinstance(identity, uuid.UUID),
            'unowned synthetic field')
    path = path_for(owner)
    original = source[path]
    donor = (public_tree(fixtures, profile)/'Catalogs/CovBindingProducts.xml').read_bytes()
    blocks = re.findall(rb'<Attribute uuid="'+DONOR_ID.encode()+rb'">.*?</Attribute>', donor, re.S)
    require(len(blocks) == 1, 'attribute donor differs')
    eol = b'\r\n' if b'\r\n' in original else b'\n'
    attr = blocks[0].replace(b'\r\n', b'\n').replace(b'\n', eol)
    attr = HELPER.replace(attr, DONOR_ID, str(identity), 'new attribute identity')
    attr = HELPER.replace(attr, '<Name>UnitOfMeasure</Name>', f'<Name>{name}</Name>', 'new attribute name')
    attr = HELPER.replace(attr, 'cfg:CatalogRef.CovBindingUnits', 'cfg:'+TARGET, 'reference target')
    if owner[0] != 'ChartOfCharacteristicTypes':
        attr = re.sub(rb'(?m)^\s*<Use>ForItem</Use>\r?\n', b'', attr)
        require(b'<Use>' not in attr, 'plain owner donor contains hierarchical usage')
    else:
        require(attr.count(b'<Use>ForItem</Use>') == 1, 'hierarchical attribute wrapper differs')
    require(attr.count(b'<Indexing>DontIndex</Indexing>') == 1 and str(identity).encode() not in original,
            'unexpected direct field index or identity')
    result = dict(source)
    if original.count(b'<ChildObjects/>') == 1:
        result[path] = original.replace(b'<ChildObjects/>',
            b'<ChildObjects>'+eol+b'\t\t\t'+attr+eol+b'\t\t</ChildObjects>')
    else:
        close = eol+b'\t\t</ChildObjects>'
        require(original.count(close) == 1 and original.count(b'<ChildObjects>') == 1,
                'unexpected own field collection')
        result[path] = original.replace(close, eol+b'\t\t\t'+attr+close)
    return result


def without_field(source, owner, attribute, original):
    """Use the exact preceding source image for this synthetic last-member edit."""
    path = path_for(owner)
    require(str(attribute[1]).encode() in source[path]
            and str(attribute[1]).encode() not in original[path], 'retired identity not in source')
    result = dict(source)
    result[path] = original[path]
    return result


def xdto(snapshot, owner):
    wire = SQL.param_plain(snapshot, PG.XDTO).decode('utf-8-sig')
    prefix,suffix = '{2,1,\r\n{\r\n{#base64:', '}\r\n}\r\n}'
    require(wire.startswith(prefix) and wire.endswith(suffix), 'invalid XDTO wire envelope')
    tree = ET.fromstring(base64.b64decode(wire[len(prefix):-len(suffix)].replace('\r\r\n',''), validate=True))
    ns = '{http://v8.1c.ru/8.1/xdto}'
    found = [el for el in tree.iter(ns+'objectType') if el.get('name') == owner[0]+'Object.'+owner[2]]
    require(len(found) == 1, 'missing exact XDTO owner')
    return {el.get('name'): el.attrib for el in found[0].findall(ns+'property')}


def field_column(number):
    require(type(number) is int and number > 0, 'invalid field number')
    return '_fld'+str(number)+'rref'


def bind_relations(snapshot, source):
    tables = {}
    for owner in OWNERS:
        identity = REF.metadata_id(source, owner[0], path_for(owner))
        number = PG.allocation(snapshot, identity, owner[3])
        tables[owner[0]] = REF.relation(snapshot, '_'+owner[3]+str(number))
    calc = tables['ChartOfCalculationTypes']
    bp = OWNERS[3]
    tables['LeadingCK'] = REF.relation(snapshot, calc+'_LeadingCK')
    tables['DisplacedCK'] = REF.relation(snapshot, calc+'_DisplacedCK')
    tables['Displacement'] = REF.relation(snapshot, '_CKindsDN'+str(PG.allocation(
        snapshot, REF.metadata_id(source, OWNERS[2][0], path_for(OWNERS[2])), 'CKindsDN')))
    tables['RoutePoints'] = REF.relation(snapshot, '_BPrPoints'+str(PG.allocation(
        snapshot, REF.metadata_id(source, bp[0], path_for(bp)), 'BPrPoints')))
    catalog = ('Catalog','Catalogs','CovTemplate','Reference')
    tables['Catalog'] = REF.relation(snapshot, '_Reference'+str(PG.allocation(
        snapshot, REF.metadata_id(source,catalog[0],path_for(catalog)),catalog[3])))
    require(len(set(tables.values())) == len(tables) and all(RELATION.fullmatch(name) for name in tables.values()),
            'ambiguous or out-of-scope physical owner relation')
    return tables


def seed_records(tables):
    """Two linked, deterministic rows in each verified synthetic application relation."""
    calc_number = int(re.fullmatch(r'_ckinds(\d+)', tables['ChartOfCalculationTypes'], re.I)[1])
    calc_parent = tables['ChartOfCalculationTypes'].lower()+'_idrref'
    result = {kind: [] for kind in tables}
    for i in (1,2):
        ref = {kind: bytes([16*n+i])*16 for n,kind in enumerate(tables,1)}
        common = lambda kind: {'_idrref':ref[kind], '_version':17+i, '_marked':i==2}
        result['ChartOfCharacteristicTypes'].append({
            **common('ChartOfCharacteristicTypes'), '_predefinedid':EMPTY_REFERENCE,
            '_code':f'C{i}', '_description':f'Characteristic{i}', '_type':None})
        result['ChartOfAccounts'].append({
            **common('ChartOfAccounts'), '_predefinedid':EMPTY_REFERENCE,
            '_parentidrref':EMPTY_REFERENCE, '_code':f'A{i}', '_description':f'Account{i}',
            '_kind':i-1, '_offbalance':i==2})
        result['ChartOfCalculationTypes'].append({
            **common('ChartOfCalculationTypes'), '_predefinedid':EMPTY_REFERENCE,
            '_code':f'K{i}', '_description':f'Calculation{i}', '_baseasact':i==1})
        result['BusinessProcess'].append({
            **common('BusinessProcess'), '_date_time':f'4026-12-0{i}T01:02:03',
            '_number':f'P{i}', '_completed':i==2, '_headtaskrref':ref['Task'], '_started':True})
        result['Task'].append({
            **common('Task'), '_businessprocessrref':ref['BusinessProcess'],
            '_pointrref':ref['RoutePoints'], '_date_time':f'4026-12-0{i}T02:03:04',
            '_number':f'T{i}', '_name':f'Task{i}', '_executed':i==2})
        result['RoutePoints'].append({'_idrref':ref['RoutePoints'], '_routepointorder':i})
        result['Displacement'].append({'_ckrefrref':ref['ChartOfCalculationTypes'], '_displnumber':i})
        implicit = {calc_parent:ref['ChartOfCalculationTypes'], '_keyfield':i.to_bytes(4,'big')}
        result['LeadingCK'].append({**implicit, '_leadingcklineno':i,
            '_leadingckleadingck_type':b'\x07', '_leadingckleadingck_rtref':calc_number.to_bytes(4,'big'),
            '_leadingckleadingck_rrref':ref['ChartOfCalculationTypes'], '_predefinedleadingcktableline':False})
        result['DisplacedCK'].append({**implicit,'_displacedcklineno':i,
            '_displacedckdisplckrref':ref['ChartOfCalculationTypes'],'_predefineddisplcktableline':False})
        # A later populated own reference points to a real test object, not
        # an arbitrary nonexistent identifier.
        result['Catalog'].append({
            **common('Catalog'), '_idrref':bytes([8+i])*16,
            '_predefinedid':EMPTY_REFERENCE, '_code':f'R{i}', '_description':f'Reference{i}'})
    return result


def ident(name, backend):
    require(backend in ('mssql','postgres') and FIELD.fullmatch(name) is not None, 'unbound physical identifier')
    return '['+name+']' if backend == 'mssql' else '"'+name+'"'


def literal(value, backend):
    if value is None:
        return 'NULL'
    if isinstance(value, bool):
        return ('0x01' if value else '0x00') if backend == 'mssql' else str(value).lower()
    if type(value) is int:
        return str(value)
    if isinstance(value, bytes):
        return '0x'+value.hex() if backend == 'mssql' else "decode('"+value.hex()+"','hex')"
    require(isinstance(value,str) and re.fullmatch(r'[A-Za-z0-9:.-]+',value), 'unbound seed value')
    return ('N' if backend == 'mssql' else '')+"'"+value+"'"


def seed_statement(snapshot, table, records, backend, db):
    require(RELATION.fullmatch(table) is not None and not REF.rows(snapshot,table), 'seed relation is not empty and owned')
    require((backend=='mssql' and re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}',db))
            or (backend=='postgres' and re.fullmatch(r'ibcmd817_registry_[0-9a-f]{8}',db)),
            'unbound synthetic seed database')
    columns = REF.catalog_for(snapshot['catalog'],table,True)['columns']
    key = 'column' if backend == 'mssql' else 'column_name'
    names = [c[key] for c in columns]
    expected = set(records[0])
    require(set(name.lower() for name in names) == expected, f'{table}: unexpected seed column census')
    if backend == 'mssql' and '_version' in expected:
        versions = [c for c in columns if c[key].lower()=='_version']
        require(len(versions)==1 and versions[0]['type'].lower() in ('timestamp','rowversion'), 'invalid rowversion source')
        names = [name for name in names if name.lower()!='_version']
    target = '['+db+'].dbo.'+ident(table,backend) if backend=='mssql' else 'public.'+ident(table,backend)
    values = ['('+','.join(literal(record[name.lower()],backend) for name in names)+')' for record in records]
    return f'INSERT INTO {target} ('+','.join(ident(name,backend) for name in names)+') VALUES '+','.join(values)+';'


def row_bytes(value, backend):
    return {'binary':base64.b64encode(value).decode('ascii')} if backend=='mssql' else '\\x'+value.hex()


def stable_rows(rows, *, omit_version=False):
    return sorted(SQL.canonical({key:value for key,value in row.items() if not(omit_version and key=='_version')})
                  for row in rows)


def cdi_key(owner, attribute):
    return owner[0]+'.'+owner[2]+'.Attribute.'+attribute[0]


class Case(OWNER.Case):
    def clean_owned(self, label, target, *, source=False):
        if not target.exists():
            require(not target.is_symlink(),'dangling cleanup link is not absence')
            self.receipt.setdefault('cycle_cleanup',{})[label] = {
                'path':str(target),'bytes':0,'status':'already absent; verified absence',
                'free_after':shutil.disk_usage(LAB).free}
            self.record()
            return
        resolved = target.resolve(strict=True)
        roots = [self.case_identity[0]]
        if self.backend=='mssql' and self.own_db.directory.exists():
            roots.append(self.own_db.directory.resolve(strict=True))
        require(any(resolved.is_relative_to(root) and resolved!=root for root in roots), 'unowned cleanup target')
        parent = OWN.path_identity(target.parent)
        identity, details = OWN.scratch_inventory(target,parent,source=source)
        entry = {'path':str(resolved),'bytes':details['bytes'],'free_before':shutil.disk_usage(LAB).free,
                 'evidence_hashes':details['evidence_hashes'],'status':'planned'}
        self.receipt.setdefault('cycle_cleanup',{})[label] = entry
        self.record()
        try:
            self.call(label+'-idle',[SQL.PS,'-NoProfile','-NonInteractive','-Command',OWN.scratch_process_guard_script([resolved])],cleanup=True)
            OWN.remove_verified_scratch(target,parent,identity)
            entry['status']='removed; verified absence'
        except Exception as error:
            entry.update(status='blocked',error=str(error))
            self.record()
            raise
        finally:
            entry['free_after']=shutil.disk_usage(LAB).free
            self.record()

    def prune_scratch(self, *, retain_database=False):
        blocked=[Path(entry['path']) for entry in self.receipt.get('cycle_cleanup',{}).values()
                 if entry['status']=='blocked']
        if not blocked:
            return super().prune_scratch(retain_database=retain_database)
        # Do not retry a denied exact deletion through its containing
        # directory. Drop custody has already been checked independently;
        # clean only disjoint owned targets and report the remaining scope.
        receipt={'complete':False,'retained':{},'free_before':shutil.disk_usage(LAB).free}
        self.receipt['cleanup']['scratch']=receipt
        targets=[entry for entry in self.run.iterdir() if OWN.disposable_case_entry(entry)]
        if self.backend=='mssql' and self.own_db.directory.exists() and not retain_database:
            targets.extend(entry for entry in self.own_db.directory.iterdir() if entry.is_file()
                           and (entry.suffix.lower() in ('.json','.bak') or entry.name in ('data.mdf','log.ldf')))
        for index,target in enumerate(sorted(targets)):
            resolved=target.resolve(strict=True)
            if any(resolved.is_relative_to(path) or path.is_relative_to(resolved) for path in blocked):
                _,details=OWN.scratch_inventory(target,OWN.path_identity(target.parent))
                receipt['retained'][str(resolved)]={'bytes':details['bytes'],'reason':'blocked exact deletion; not retried'}
            else:
                try:
                    self.clean_owned(f'final-disjoint-{index}',target)
                except Exception as error:
                    receipt['retained'][str(resolved)]={'reason':'disjoint cleanup blocked','error':str(error)}
        receipt['free_after']=shutil.disk_usage(LAB).free
        self.receipt['success']=False
        self.record()

    def capture(self,label):
        snapshot = super().capture(label)
        # The normalized census is hashed and discarded by PG.Case. The
        # raw MSSQL snapshot helper copies are no longer needed either.
        if self.backend=='mssql':
            for suffix in ('rows','catalog'):
                self.clean_owned(label+'-raw-'+suffix,self.own_db.directory/(label+'-'+suffix+'.json'))
        return snapshot

    def seed_all(self,snapshot,tables):
        records = seed_records(tables)
        self.custody('seed-all-custody',self.own_db)
        statements=[seed_statement(snapshot,tables[kind],rows,self.backend,self.own_db.name) for kind,rows in records.items()]
        sql='\n'.join(statements)
        if self.backend=='mssql':
            self.ms('seed-all','SET NOCOUNT ON; '+sql)
        else:
            self.pg('seed-all',self.own_db.name,sql)
        actual=self.capture('seeded')
        for kind,table in tables.items():
            rows=REF.rows(actual,table)
            require(len(rows)==len(records[kind]), f'{kind}: seeded row census differs')
            for name,value in records[kind][0].items():
                if isinstance(value,bytes):
                    require({SQL.canonical(row[name]) for row in rows}=={
                        SQL.canonical(row_bytes(entry[name],self.backend)) for entry in records[kind]},
                        f'{kind}: retained reference seed differs')
        return actual

    def primary(self,label,table):
        if self.backend!='postgres':
            return None
        require(RELATION.fullmatch(table) and table==table.lower(),'unbound primary key relation')
        self.custody(label+'-custody',self.own_db)
        rows=json.loads(self.pg(label,self.own_db.name,
            "SELECT coalesce(json_agg(json_build_object('constraint',c.conname,'index',k.relname,'definition',pg_get_constraintdef(c.oid),'valid',c.convalidated AND i.indisvalid AND i.indisready,'primary',i.indisprimary,'unique',i.indisunique)),'[]'::json) FROM pg_constraint c JOIN pg_class k ON k.oid=c.conindid JOIN pg_index i ON i.indexrelid=k.oid "
            f"WHERE c.conrelid='public.{table}'::regclass AND c.contype='p';"))
        require(len(rows)<=1,'ambiguous primary constraint')
        if not rows:
            require('_' in table[1:], 'main reference relation lacks primary key')
            return None
        fact=rows[0]
        require(fact['definition']=='PRIMARY KEY (_idrref)' and fact['valid'] and fact['primary'] and fact['unique']
                and fact['constraint']==fact['index'] and re.fullmatch(re.escape(table)+r'(?:ng)?_pkey[0-9]*',fact['index']),
                'unmeasured primary key identity or semantics')
        self.receipt[label]=fact
        self.record()
        return fact['index']

    def index_semantics(self,entries,table,primary):
        if self.backend=='postgres':
            if primary is not None:
                primary_rows=[e for e in entries if e['indexname']==primary]
                require(len(primary_rows)==1 and primary_rows[0]['indexdef']==
                        f'CREATE UNIQUE INDEX {primary} ON public.{table} USING btree (_idrref)','physical PK differs')
            return sorted(SQL.canonical(entry) for entry in entries if entry['indexname']!=primary)
        return OWNER.Case.owner_indexes(self,entries,table,primary)

    def fill(self,label,table,number):
        require(RELATION.fullmatch(table) and re.fullmatch(r'_fld\d+rref',field_column(number)),
                'unbound populated field')
        self.custody(label+'-custody',self.own_db)
        field=ident(field_column(number),self.backend)
        value=literal(bytes([9])*16,self.backend)
        if self.backend=='mssql':
            self.ms(label,f'SET NOCOUNT ON; UPDATE [{self.own_db.name}].dbo.{ident(table,self.backend)} SET {field}={value};')
        else:
            self.pg(label,self.own_db.name,f'UPDATE public.{ident(table,self.backend)} SET {field}={value};')
        snapshot=self.capture(label+'-after')
        require(all(row[field_column(number)]==row_bytes(bytes([9])*16,self.backend)
                    for row in REF.rows(snapshot,table)),'field not populated before retirement')
        return snapshot

    def verify_transition(self,label,before,after,owner,attr,source,tables,pk_before,adding):
        require(SQL.stage_empty(after),'publication left ConfigSave')
        main=tables[owner[0]]
        touched=[main] + ([tables['LeadingCK'],tables['DisplacedCK']] if owner[0]=='ChartOfCalculationTypes' else [])
        touched_names={t.lower() for t in touched}
        delta=SQL.differences(before,after)
        require({name.lower() for name in delta['nonservice_tables_changed']}<=touched_names|{'dbschema','schemastorage'},
                'unrelated relation data changed')
        require(OWNER.other_catalog(before['catalog'],touched_names)==OWNER.other_catalog(after['catalog'],touched_names),
                'unrelated physical catalog changed')
        max_before,old_entries,holes=REF.allocation_rows(before)
        max_after,new_entries,_=REF.allocation_rows(after)
        if adding:
            number=(holes[0] if self.profile=='8.5.1.1529' and holes else max_before+1)
            require(set(new_entries)==set(old_entries)|{(str(attr[1]),'Fld',number)}
                    and max_after==max(max_before,number),'actual own-field global allocation differs')
        else:
            number=PG.allocation(before,attr[1],'Fld')
            require((max_before,old_entries,holes)==REF.allocation_rows(after),'retirement changed retained DBNames allocations')
        column=field_column(number)
        for table in touched:
            old=REF.rows(before,table)
            new=REF.rows(after,table)
            require(len(old)==len(new)==2,'expected populated owner/standard section rows')
            if table==main:
                old=sorted(old,key=lambda row:SQL.canonical(row['_idrref']))
                new=sorted(new,key=lambda row:SQL.canonical(row['_idrref']))
                for a,b in zip(old,new,strict=True):
                    require(set(b)==(set(a)|{column} if adding else set(a)-{column}),'owner column membership differs')
                    require((b[column]==row_bytes(EMPTY_REFERENCE,self.backend) if adding
                             else a[column]==row_bytes(bytes([9])*16,self.backend)),'default/populated retired field differs')
                    require(all(b[k]==v for k,v in a.items() if k not in (column,'_version')),
                            'retained owner cells changed')
                    require(b['_version']!=a['_version'] if self.backend=='mssql' else b['_version']==0,
                            'unexpected rebuilt rowversion policy')
            else:
                require(stable_rows(old)==stable_rows(new),'standard calculation subtable values changed')
            old_def=REF.catalog_for(before['catalog'],table,True)
            new_def=REF.catalog_for(after['catalog'],table,True)
            key='column' if self.backend=='mssql' else 'column_name'
            if table==main:
                newer,earlier=(new_def,old_def) if adding else (old_def,new_def)
                require([c for c in newer['columns'] if c[key].lower()!=column]==earlier['columns'],
                        'retained owner column definitions differ')
                selected=[c for c in newer['columns'] if c[key].lower()==column]
                require(len(selected)==1,'missing exact physical reference column')
                c=selected[0]
                require((c['type'].lower()=='binary' and c['max_length']==16 and not c['nullable']) if self.backend=='mssql'
                        else (c['udt_name']=='bytea' and c['is_nullable']=='NO'),'added/retired reference storage differs')
            else:
                require(old_def['columns']==new_def['columns'],'calculation companion columns differ')
            primary_after=self.primary(label+'-pk-'+table.lower(),table)
            require(self.index_semantics(old_def['indexes'],table,pk_before[table])==
                    self.index_semantics(new_def['indexes'],table,primary_after),'retained index semantics differ')
        properties=xdto(after,owner)
        registry=SQL.registry_plain(after).decode('utf-8-sig')
        if adding:
            prop=properties.get(attr[0],{})
            require(prop.get('type','').split(':')[-1]==TARGET and 'lowerBound' not in prop,'XDTO property differs')
            parent=REF.metadata_id(source,owner[0],path_for(owner))
            require(len(re.findall(re.escape(str(attr[1]))+r',\s*'+re.escape(str(parent))+r',\s*\d+,\s*"'+re.escape(attr[0])+r'"',registry,re.I))==1,
                    'registry attribute is not bound to its declared owner')
        else:
            require(attr[0] not in properties and str(attr[1]).lower() not in registry.lower(),'retired registry/XDTO member remains')
        # Unchanged companion data and indexes are included in complete
        # unrelated snapshots, also explicitly assert the expected row census.
        for kind in ('LeadingCK','DisplacedCK','Displacement','RoutePoints'):
            table=tables[kind]
            require(len(REF.rows(after,table))==2,'companion rows lost')
        self.receipt[label]={'field':str(attr[1]),'number':number,'adding':adding,'touched':touched,
                             'rows':2,'unrelated_data_and_catalog_exact':True,'registry_xdto':True}
        self.record()
        return number

    def verify_export(self,label,target,ids,owner,attr,adding):
        out=self.run/(label+'-export')
        self.export(label+'-export',out)
        actual=REF.source_tree(out)
        require(actual==target,'canonical owner source differs from the independently prepared edit')
        next_ids,_=OWN.dump_info((out/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        key=cdi_key(owner,attr)
        if adding:
            require(set(next_ids)-set(ids)=={key} and next_ids[key][0]==str(attr[1])
                    and all(next_ids.get(k)==v for k,v in ids.items()),'ConfigDumpInfo addition differs')
        else:
            require(set(ids)-set(next_ids)=={key} and all(next_ids.get(k)==v for k,v in ids.items() if k!=key),
                    'ConfigDumpInfo retirement differs')
        self.receipt[label+'-source']={'source_sha256':HELPER.hashes(actual),'metadata_identities':len(next_ids),'exact':True}
        self.record()
        self.clean_owned(label+'-export-cleanup',out,source=True)
        return next_ids

    def artifact_paths(self):
        root=self.run/'candidate-data/config-apply-recovery'
        return root,set(root.iterdir()) if root.is_dir() else set()

    def transition(self,label,source,target,ids,owner,attr,tables,before,adding):
        authored=self.run/(label+'-source')
        REF.write_tree(authored,target)
        touched=[tables[owner[0]]]+([tables['LeadingCK'],tables['DisplacedCK']] if owner[0]=='ChartOfCalculationTypes' else [])
        pk_before={table:self.primary(label+'-pk-before-'+table.lower(),table) for table in touched}
        self.import_source(label+'-import',authored)
        staged=self.capture(label+'-staged')
        self.stage_change(label+'-only-stage',before,staged)
        self.clean_owned(label+'-source-cleanup',authored,source=True)
        if adding and owner[0]=='Task' and attr==ATTRIBUTES[4]:
            self.companion_drift(label+'-drift',staged,tables['RoutePoints'])
        backup=self.own_db.directory/(label+'.bak') if self.backend=='mssql' else None
        root,prior=self.artifact_paths()
        self.structural_apply(label+'-apply',staged,backup)
        artifacts=set(root.iterdir())-prior if root.is_dir() else set()
        if self.backend=='postgres':
            require(len(artifacts)==1,'missing sole retained generation recovery artifact')
        after=self.capture(label+'-applied')
        number=self.verify_transition(label+'-verified',before,after,owner,attr,source,tables,pk_before,adding)
        ids_after=self.verify_export(label,target,ids,owner,attr,adding)
        self.apply(label+'-repeat',after)
        self.exact(label+'-repeat-exact',after,self.capture(label+'-repeated'))
        recover=(self.args.recovery_scope=='all' or
                 (self.args.recovery_scope=='representative' and
                  ((adding and owner[0]=='ChartOfCalculationTypes') or (not adding and owner[0]=='Task'))))
        if recover:
            if backup:
                self.restore_backup(backup,prefix=label+'-restore')
            else:
                self.recover(label+'-restore',next(iter(artifacts)))
            self.exact(label+'-recovered-stage',staged,self.capture(label+'-recovered'))
            # A resumed stage must itself publish correct data and schema.
            replay_backup=self.own_db.directory/(label+'-replay.bak') if backup else None
            root,existing=self.artifact_paths()
            self.structural_apply(label+'-replay',staged,replay_backup)
            replay=self.capture(label+'-replayed')
            actual_number=self.verify_transition(label+'-replay-verified',before,replay,owner,attr,source,tables,pk_before,adding)
            require(actual_number==number,'recovery replay allocated a different field')
            require(self.verify_export(label+'-replay',target,ids,owner,attr,adding)==ids_after,
                    'replay changed configuration identities')
            after=replay
            artifacts |= set(root.iterdir())-existing if root.is_dir() else set()
            if replay_backup:
                self.clean_owned(label+'-replay-backup-cleanup',replay_backup)
        if backup:
            self.clean_owned(label+'-backup-cleanup',backup)
        for index,artifact in enumerate(sorted(artifacts)):
            self.clean_owned(label+f'-artifact-{index}-cleanup',artifact)
        self.receipt[label+'-recovery']={'exact_recovery_and_replay':recover,
                                       'scope':self.args.recovery_scope}
        self.record()
        return after,ids_after,number

    def companion_drift(self,label,staged,point):
        require(RELATION.fullmatch(point) and point.lower().startswith('_bprpoints'),'unbound companion drift control')
        self.custody(label+'-custody',self.own_db)
        column='_retained_witness_control'
        require(all(column not in row for row in REF.rows(staged,point)),'control column exists')
        if self.backend=='mssql':
            target=f'[{self.own_db.name}].dbo.{ident(point,self.backend)}'
            add=f'ALTER TABLE {target} ADD [{column}] binary(16) NULL;'
            drop=f'ALTER TABLE {target} DROP COLUMN [{column}];'
            run=lambda step,sql:self.ms(step,sql)
        else:
            target='public.'+ident(point,self.backend)
            add=f'ALTER TABLE {target} ADD COLUMN "{column}" bytea;'
            drop=f'ALTER TABLE {target} DROP COLUMN "{column}";'
            run=lambda step,sql:self.pg(step,self.own_db.name,sql)
        run(label+'-alter',add)
        try:
            corrupted=self.capture(label+'-corrupt')
            backup=self.own_db.directory/(label+'.bak') if self.backend=='mssql' else None
            root,prior=self.artifact_paths()
            result=self.config(label+'-refuse',self.own_db,'config','apply','--dynamic=disable','--force',
                               *(['--recovery-backup='+str(backup)] if backup else []),accepted=None)
            require(result.returncode!=0,'mismatched companion actual shape was accepted')
            diagnostic=(result.stdout+result.stderr).decode('utf8','replace').lower()
            require(any(word in diagnostic for word in ('companion','bprpoints','physical','structure','columns')),
                    'companion refusal diagnostic not tied to physical source')
            self.exact(label+'-refused-exact',corrupted,self.capture(label+'-refused'))
            if backup:
                self.clean_owned(label+'-backup-cleanup',backup)
            for index,artifact in enumerate(sorted(set(root.iterdir())-prior if root.is_dir() else set())):
                self.clean_owned(label+f'-artifact-{index}-cleanup',artifact)
        finally:
            self.custody(label+'-restore-custody',self.own_db)
            run(label+'-restore',drop)
            self.exact(label+'-restored-exact',staged,self.capture(label+'-restored'))
        self.receipt[label+'-proof']={'refused':True,'exact_preimage_restored':True}
        self.record()

    def run_case(self):
        authored=self.run/'initial-source'
        REF.write_tree(authored,initial_source(self.args.fixtures,self.profile))
        self.create(self.own_db)
        self.config('create',self.own_db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',authored)
        self.apply('initial-apply',self.capture('initial-stage'))
        initial=self.capture('initial-applied')
        self.clean_owned('initial-source-cleanup',authored,source=True)
        original=self.run/'baseline-export'
        self.export('baseline-export',original)
        source=REF.source_tree(original)
        ids,_=OWN.dump_info((original/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        original_ids=dict(ids)
        original_source=dict(source)
        self.clean_owned('baseline-export-cleanup',original,source=True)
        _,initial_artifacts=self.artifact_paths()
        for index,artifact in enumerate(sorted(initial_artifacts)):
            self.clean_owned(f'initial-artifact-{index}-cleanup',artifact)
        tables=bind_relations(initial,source)
        self.receipt['physical_relations']=tables
        current=self.seed_all(initial,tables)
        additions=[]
        # The same DB is reused; each staged edit changes only one owner.
        # Add all before retirement to keep the distinct mixed-family field
        # counter proof separate from historical vacancy eviction.
        for owner,attr in zip(OWNERS,ATTRIBUTES,strict=True):
            if self.args.same_owner and owner[0]=='Task':
                anchor_target=add_field(self.args.fixtures,self.profile,source,owner,ANCHOR)
                current,ids,number=self.transition('add-task-anchor',source,anchor_target,ids,owner,ANCHOR,tables,current,True)
                additions.append((owner,ANCHOR,source,number))
                source=anchor_target
                current=self.fill('populate-task-anchor',tables[owner[0]],number)
            target=add_field(self.args.fixtures,self.profile,source,owner,attr)
            current,ids,number=self.transition('add-'+owner[0],source,target,ids,owner,attr,tables,current,True)
            additions.append((owner,attr,source,number))
            source=target
        for owner,attr,prior_source,number in reversed(additions):
            label='retire-task-anchor' if attr==ANCHOR else 'retire-'+owner[0]
            current=self.fill(label+'-populate',tables[owner[0]],number)
            target=without_field(source,owner,attr,prior_source)
            current,ids,_=self.transition(label,source,target,ids,owner,attr,tables,current,False)
            source=target
        require(source==original_source and ids==original_ids, 'complete owner retirement did not restore original source/identity census')
        self.receipt.update(success=True,native_invocations=0,owner_families=len(OWNERS),exact_source=True,
                            recovery_scope=self.args.recovery_scope,same_owner_anchor=self.args.same_owner)
        self.record()


def verify_pin(fixtures):
    pointer=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pointer)==4 and pointer[:2]==['160000','commit'],'source gitlink absent')
    actual=subprocess.check_output(['git','-C',str(fixtures),'rev-parse','HEAD'],text=True,timeout=30).strip()
    require(actual==pointer[2], 'read-only public fixture pin differs')
    OWN.path_identity(fixtures)
    owners=[('Catalog','Catalogs','CovTemplate','Reference'),*OWNERS]
    relevant=[f'coverage/{profile}/combined/native/{path_for(owner)}'
              for profile in REF.PROFILES for owner in owners]
    relevant += [f'coverage/{profile}/combined/native/Catalogs/CovBindingProducts.xml'
                 for profile in REF.PROFILES]
    changed=subprocess.check_output(['git','-C',str(fixtures),'diff','--name-only','HEAD','--',*relevant],
                                    text=True,timeout=30)
    require(not changed.strip(),'read-only public fixture differs from pin')
    return actual


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary',required=True,type=Path)
    p.add_argument('--binary-sha256',required=True)
    p.add_argument('--commit',required=True)
    p.add_argument('--fixtures',required=True,type=Path)
    p.add_argument('--backend',choices=('mssql','postgres','all'),default='all')
    p.add_argument('--profile',action='append',choices=REF.PROFILES)
    p.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'))
    p.add_argument('--recovery-scope',choices=('all','representative'),default='all')
    p.add_argument('--same-owner',action='store_true',help='preserve a second populated Task field during independent add/remove')
    p.add_argument('--execute',action='store_true')
    p.add_argument('--confirm-owned-targets',action='store_true')
    args=p.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed binary differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    args.fixtures=args.fixtures.resolve(strict=True)
    pin=verify_pin(args.fixtures)
    backends=('mssql','postgres') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file(),'MSSQL custody tool unavailable')
        args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items():
            require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    else:
        args.sqlcmd=None
    if 'postgres' in backends:
        require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    args.native27=args.native85=args.binary
    profiles=args.profile or REF.PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    plans={profile:HELPER.hashes(initial_source(args.fixtures,profile)) for profile in profiles}
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+3*SQL.GIB
    print(json.dumps({'cases':len(profiles)*len(backends),'owners':len(OWNERS),'native_invocations':0,
                      'eligible':eligible,'recovery_scope':args.recovery_scope}),flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-retained-physical-sql-'+uuid.uuid4().hex)
    root.mkdir()
    print(root,flush=True)
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),
              'fixture_commit':pin,'native_invocations':0,'recovery_scope':args.recovery_scope,'complete':False,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        for backend in backends:
            require(shutil.disk_usage(LAB).free>=SQL.RESERVE+3*SQL.GIB,'next independent case exceeds reserve')
            case=Case(args,root,backend,(profile,'physical-owner-fields',REPO,REPO,{'source':plans[profile]},
                                         {'source':plans[profile]},None))
            try:
                case.run_case()
            except Exception as error:
                case.receipt.update(success=False,error=str(error))
                case.record()
            finally:
                case.cleanup()
            manifest['cases'].append({'profile':profile,'backend':backend,'success':case.receipt.get('success',False),
                'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],
                'receipt_sha256':HELPER.sha(case.run/'manifest.json')})
            SQL.save(root/'manifest.json',manifest)
            if not OWN.cleanup_complete(case.receipt):
                print('cleanup incomplete; stopping',root/'manifest.json',flush=True)
                return 1
    manifest['complete']=True
    SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
