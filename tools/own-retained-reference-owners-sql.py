"""Composed retained Document + registration-free ExchangePlan own fields.

Uses the previously sealed public reference-family source and the same bound
SQL custody, snapshot and recovery helpers. No native platform process.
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
SPEC = importlib.util.spec_from_file_location('reference_family', Path(__file__).with_name('own-retained-reference-sql.py'))
REF = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(REF)
PG, OWN, SQL, LAB, HELPER, REPO = REF.PG, REF.OWN, REF.SQL, REF.LAB, REF.HELPER, REF.REPO
require = REF.require
OWNERS = (
    ('ExchangePlan', 'ExchangePlans/CovTemplate.xml', 'Node', 'NodeRefField', uuid.UUID(int=0x87502102), 'DocumentRef.CovTemplate'),
    ('Document', 'Documents/CovTemplate.xml', 'Document', 'DocumentRefField', uuid.UUID(int=0x87502101), 'CatalogRef.CovTemplate'),
)


def edit_source(profile, source, specs=OWNERS):
    public = REPO / f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native'
    donor = (public/'Catalogs/CovBindingProducts.xml').read_bytes()
    blocks = re.findall(rb'<Attribute uuid="70c725c6-f28c-5078-aa6a-9abe0eac6aae">.*?</Attribute>', donor, re.S)
    require(len(blocks)==1, 'attribute public donor differs')
    result = dict(source)
    for _, path, _, name, identity, target in specs:
        original = source[path]
        eol = b'\r\n' if b'\r\n' in original else b'\n'
        attr = blocks[0].replace(b'\r\n', b'\n').replace(b'\n', eol)
        attr = HELPER.replace(attr,'70c725c6-f28c-5078-aa6a-9abe0eac6aae',str(identity),'new attribute identity')
        attr = HELPER.replace(attr,'<Name>UnitOfMeasure</Name>',f'<Name>{name}</Name>','new attribute name')
        attr = HELPER.replace(attr,'cfg:CatalogRef.CovBindingUnits','cfg:'+target,'reference target')
        attr = re.sub(rb'(?m)^\s*<Use>ForItem</Use>\r?\n', b'', attr)
        require(b'<Use>' not in attr and str(identity).encode('ascii') not in original, 'plain owner donor framing or identity differs')
        if original.count(b'<ChildObjects/>')==1:
            result[path] = original.replace(b'<ChildObjects/>', b'<ChildObjects>'+eol+b'\t\t\t'+attr+eol+b'\t\t</ChildObjects>')
        else:
            close=eol+b'\t\t</ChildObjects>'
            require(original.count(close)==1 and original.count(b'<ChildObjects>')==1,'existing own field collection differs')
            result[path]=original.replace(close,eol+b'\t\t\t'+attr+close)
    return result


def subsequent_specs(sequence):
    require(sequence in (1,2),'invalid controlled subsequent allocation')
    return tuple((kind,path,allocation,name+'Next'+str(sequence),uuid.UUID(int=0x87503000+sequence*16+index),target)
                 for index,(kind,path,allocation,name,_,target) in enumerate(OWNERS))


def xdto(snapshot, kind):
    text=SQL.param_plain(snapshot,PG.XDTO).decode('utf-8-sig')
    prefix,suffix='{2,1,\r\n{\r\n{#base64:','}\r\n}\r\n}'
    require(text.startswith(prefix) and text.endswith(suffix),'invalid XDTO wire envelope')
    tree=ET.fromstring(base64.b64decode(text[len(prefix):-len(suffix)].replace('\r\r\n',''),validate=True))
    ns='{http://v8.1c.ru/8.1/xdto}'
    owner=[el for el in tree.iter(ns+'objectType') if el.get('name')==kind+'Object.CovTemplate']
    require(len(owner)==1,'missing exact XDTO owner')
    return {el.get('name'): el.attrib for el in owner[0].findall(ns+'property')}


def other_catalog(catalog, tables):
    return {kind:[row for row in entries if str(row.get('table',row.get('table_name',row.get('tablename','')))).lower() not in tables]
            for kind,entries in catalog.items()}


class Case(REF.Case):
    def cleanup(self):
        db=self.own_db
        usage={'name':db.name,'backend':self.backend,'free_before':shutil.disk_usage(LAB).free}
        try:
            if db.created:
                self.custody('size-before-cleanup-custody',db,cleanup=True)
                if self.backend=='mssql':
                    size=self.ms('size-before-cleanup',f"SET NOCOUNT ON; SELECT CONVERT(varchar(30),SUM(CONVERT(bigint,size))*8192) FROM sys.master_files WHERE database_id=DB_ID(N'{db.name}');",cleanup=True)
                    usage['directory']=str(db.directory)
                else:
                    size=self.pg('size-before-cleanup','postgres',f"SELECT pg_database_size('{db.name}');",cleanup=True)
                usage['database_bytes']=int(size)
            else:
                usage['database_bytes']=0
        except Exception as error:
            usage['measurement_error']=str(error)
            self.receipt['success']=False
        finally:
            self.receipt['cleanup']['database_usage']=usage
            try:
                self.record()
            finally:
                try:
                    super().cleanup()
                finally:
                    usage['free_after']=shutil.disk_usage(LAB).free
                    usage['status']=self.receipt['cleanup'].get('candidate','absence not verified')
                    self.record()

    def seed_owners(self, doc, node):
        require(re.fullmatch(r'_document\d+',doc,re.I) and re.fullmatch(r'_node\d+',node,re.I),'unbound seed tables')
        db=self.own_db
        self.custody('seed-owners-custody',db)
        if self.backend=='mssql':
            self.ms('seed-owners',f"SET NOCOUNT ON; INSERT [{db.name}].dbo.[{doc}] (_IDRRef,_Marked,_Date_Time,_Number,_Posted) VALUES(CONVERT(binary(16),123),0x00,'4026-12-05T00:00:00',N'A',0x00),(CONVERT(binary(16),124),0x00,'4026-12-06T00:00:00',N'B',0x00); INSERT [{db.name}].dbo.[{node}] (_IDRRef,_Marked,_Code,_Description,_SentNo,_ReceivedNo,_PredefinedID,_LastUpdate) VALUES(CONVERT(binary(16),125),0x00,N'R1',N'Other',3,9,CONVERT(binary(16),0),'4026-12-05T00:00:00');")
        else:
            self.pg('seed-owners',db.name,f"INSERT INTO public.\"{doc}\" (_idrref,_version,_marked,_date_time,_number,_posted) VALUES(decode(repeat('01',16),'hex'),17,false,'4026-12-05 00:00:00'::timestamp,'A'::public.mvarchar(9),false),(decode(repeat('02',16),'hex'),19,false,'4026-12-06 00:00:00'::timestamp,'B'::public.mvarchar(9),false); INSERT INTO public.\"{node}\" (_idrref,_version,_marked,_code,_description,_sentno,_receivedno,_predefinedid,_lastupdate) VALUES(decode(repeat('03',16),'hex'),23,false,'R1'::public.mvarchar(9),'Other'::public.mvarchar(25),3,9,decode(repeat('00',16),'hex'),'4026-12-05 00:00:00'::timestamp);")

    def owner_primary(self,label,table):
        if self.backend!='postgres':
            return None
        require(re.fullmatch(r'_(?:document|node)\d+',table),'unbound PK query')
        self.custody(label+'-custody',self.own_db)
        rows=json.loads(self.pg(label,self.own_db.name,
            "SELECT coalesce(json_agg(json_build_object('constraint',c.conname,'index',k.relname,'definition',pg_get_constraintdef(c.oid),'valid',c.convalidated AND i.indisvalid AND i.indisready,'primary',i.indisprimary,'unique',i.indisunique)),'[]'::json) FROM pg_constraint c JOIN pg_class k ON k.oid=c.conindid JOIN pg_index i ON i.indexrelid=k.oid "
            f"WHERE c.conrelid='public.{table}'::regclass AND c.contype='p';"))
        require(len(rows)==1,'missing unique primary constraint')
        fact=rows[0]
        require(fact['definition']=='PRIMARY KEY (_idrref)' and fact['valid'] and fact['primary'] and fact['unique'] and fact['constraint']==fact['index'],'owner PK semantics differ')
        require(re.fullmatch(table+r'(?:ng)?_pkey[0-9]*',fact['index']),'unbound generated primary index name')
        self.receipt[label]=fact
        self.record()
        return fact['index']

    def owner_indexes(self, entries, table, primary):
        if self.backend=='postgres':
            found=[entry for entry in entries if entry['indexname']==primary]
            require(len(found)==1 and found[0]['indexdef']==f'CREATE UNIQUE INDEX {primary} ON public.{table} USING btree (_idrref)','owner primary index definition differs')
            return sorted(SQL.canonical(entry) for entry in entries if entry['indexname']!=primary)
        return sorted(SQL.canonical({k:v for k,v in entry.items() if k!='id' and not(entry.get('primary') and k=='name')}) for entry in entries)

    def verify_published(self,before,after,tables,pk_before,source,specs=OWNERS,retired=(),label='publication'):
        require(SQL.stage_empty(after),'ConfigSave remains after publication')
        delta=SQL.differences(before,after)
        hosts={t.lower() for t in tables.values()}
        require({name.lower() for name in delta['nonservice_tables_changed']} <= hosts|{'dbschema','schemastorage'},'unrelated nonservice table changed')
        require(other_catalog(before['catalog'],hosts)==other_catalog(after['catalog'],hosts),'unrelated physical catalog changed')
        old_max,old_entries,holes=REF.allocation_rows(before)
        new_max,new_entries,_=REF.allocation_rows(after)
        numbers=((holes if self.profile=='8.5.1.1529' else [])+list(range(old_max+1,old_max+len(specs)+1)))[:len(specs)]
        expected=[(str(spec[4]),'Fld',num) for spec,num in zip(specs,numbers,strict=True)]
        require(set(retired)<=set(old_entries) and not set(numbers)&{entry[2] for entry in retired},'historical number prematurely reused')
        require(set(new_entries)==((set(old_entries)-set(retired))|set(expected)) and new_max==max(old_max,*numbers),'owner global allocation differs')
        proof={}
        for (kind,path,_,name,identity,target),number in zip(specs,numbers,strict=True):
            table=tables[kind]
            prev=sorted(REF.rows(before,table),key=lambda row: row['_number' if kind=='Document' else '_code'])
            current=sorted(REF.rows(after,table),key=lambda row: row['_number' if kind=='Document' else '_code'])
            require(len(prev)==len(current)==2,'expected two populated owner rows')
            col='_fld'+str(number)+'rref'
            empty={'binary':base64.b64encode(bytes(16)).decode('ascii')} if self.backend=='mssql' else '\\x'+'00'*16
            for old,new in zip(prev,current,strict=True):
                require(set(new)==set(old)|{col} and new[col]==empty,'new owner reference column/default differs')
                require(all(new[k]==v for k,v in old.items() if k!='_version'),'old owner record changed')
                require(new['_version']!=old['_version'] if self.backend=='mssql' else new['_version']==0,'unexpected owner rowversion policy')
            old_def=REF.catalog_for(before['catalog'],table,True)
            new_def=REF.catalog_for(after['catalog'],table,True)
            key='column' if self.backend=='mssql' else 'column_name'
            new_columns=[c for c in new_def['columns'] if c[key].lower()==col]
            require(len(new_columns)==1 and [c for c in new_def['columns'] if c[key].lower()!=col]==old_def['columns'],'old owner column definitions differ')
            c=new_columns[0]
            require((c['type'].lower()=='binary' and c['max_length']==16 and not c['nullable']) if self.backend=='mssql' else (c['udt_name']=='bytea' and c['is_nullable']=='NO'),'invalid physical owner field')
            pk_after=self.owner_primary(label+'-pk-'+kind,table)
            require(self.owner_indexes(old_def['indexes'],table,pk_before[kind])==self.owner_indexes(new_def['indexes'],table,pk_after),'owner secondary indexes differ')
            prop=xdto(after,kind).get(name,{})
            require(prop.get('type','').split(':')[-1]==target and 'lowerBound' not in prop,'owner XDTO property differs')
            owner=REF.metadata_id(source,kind,path)
            registry=SQL.registry_plain(after).decode('utf-8-sig')
            require(len(re.findall(re.escape(str(identity))+r',\s*'+re.escape(str(owner))+r',\s*\d+,\s*"'+re.escape(name)+r'"',registry,re.I))==1,'registry attribute is not bound to exact owner')
            proof[kind]={'rows':len(current),'allocation':number,'empty_reference':True,'xdto_and_registry':True}
        self.receipt[label]=proof
        self.record()
        return proof

    def retire_fields(self, source, original_ids, tables, artifacts):
        """Exercise the inverse on the very same populated owned database."""
        db=self.own_db
        proof=self.receipt['publication']
        for kind,_,_,_,_,_ in OWNERS:
            table=tables[kind]
            number=proof[kind]['allocation']
            column='_fld'+str(number)+'rref'
            require(re.fullmatch(r'_(?:document|node)\d+',table,re.I) and re.fullmatch(r'_fld\d+rref',column),'unbound retirement target')
            self.custody('populate-retire-'+kind+'-custody',db)
            if self.backend=='mssql':
                self.ms('populate-retire-'+kind,f"SET NOCOUNT ON; UPDATE [{db.name}].dbo.[{table}] SET [{column}]=0x"+'09'*16+';')
            else:
                self.pg('populate-retire-'+kind,db.name,f'UPDATE public."{table}" SET "{column}"=decode(repeat(\'09\',16),\'hex\');')
        before=self.capture('retirement-before')
        pk={kind:self.owner_primary('retirement-pk-before-'+kind,table) for kind,table in tables.items()}
        authored=self.run/'retirement-source'
        REF.write_tree(authored,source)
        self.import_source('retirement-import',authored)
        staged=self.capture('retirement-staged')
        self.stage_change('retirement-only-stage',before,staged)
        if self.backend=='mssql':
            self.verify_retiring_owner_shape(staged,tables)
        backup=db.directory/'retirement.bak' if self.backend=='mssql' else None
        previous=set(artifacts.iterdir()) if artifacts.is_dir() else set()
        self.structural_apply('retirement-apply',staged,backup)
        artifact=None
        if not backup:
            created=set(artifacts.iterdir())-previous
            require(len(created)==1,'missing sole retirement recovery artifact')
            artifact=next(iter(created))
        after=self.capture('retirement-applied')
        require(SQL.stage_empty(after),'retirement left ConfigSave')
        hosts={table.lower() for table in tables.values()}
        delta=SQL.differences(before,after)
        require({name.lower() for name in delta['nonservice_tables_changed']}<=hosts|{'dbschema','schemastorage'},'retirement changed unrelated data')
        require(other_catalog(before['catalog'],hosts)==other_catalog(after['catalog'],hosts),'retirement changed unrelated physical catalog')
        require(REF.allocation_rows(before)==REF.allocation_rows(after),'removal apply must retain DBNames allocations')
        registry=SQL.registry_plain(after).decode('utf-8-sig')
        retired={}
        for kind,_,_,name,identity,target in OWNERS:
            table=tables[kind];column='_fld'+str(proof[kind]['allocation'])+'rref'
            sortkey='_number' if kind=='Document' else '_code'
            old=sorted(REF.rows(before,table),key=lambda row:row[sortkey])
            new=sorted(REF.rows(after,table),key=lambda row:row[sortkey])
            nonempty={'binary':base64.b64encode(bytes([9])*16).decode('ascii')} if self.backend=='mssql' else '\\x'+'09'*16
            require(len(old)==len(new)==2,'retirement lost populated owner records')
            for prior,current in zip(old,new,strict=True):
                require(prior[column]==nonempty,'retired field was not populated')
                require(set(current)==set(prior)-{column} and all(current[k]==v for k,v in prior.items() if k not in (column,'_version')),'retirement changed retained owner values')
                require(current['_version']!=prior['_version'] if self.backend=='mssql' else current['_version']==0,'retirement rowversion policy differs')
            old_def=REF.catalog_for(before['catalog'],table,True)
            new_def=REF.catalog_for(after['catalog'],table,True)
            key='column' if self.backend=='mssql' else 'column_name'
            require([c for c in old_def['columns'] if c[key].lower()!=column]==new_def['columns'],'retirement changed retained column definitions')
            pk_after=self.owner_primary('retirement-pk-after-'+kind,table)
            require(self.owner_indexes(old_def['indexes'],table,pk[kind])==self.owner_indexes(new_def['indexes'],table,pk_after),'retirement changed owner indexes')
            require(name not in xdto(after,kind) and str(identity).lower() not in registry.lower(),'retired property or registry identity remains')
            retired[kind]={'rows':len(new),'allocation':proof[kind]['allocation'],'nonempty_before':True,'cache_removed':True}
        out=self.run/'retirement-export'
        self.export('retirement-export',out)
        require(REF.source_tree(out)==source,'retired owner canonical source differs')
        ids,_=OWN.dump_info((out/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        require(ids==original_ids,'retirement changed retained metadata identities')
        self.apply('retirement-repeat',after)
        self.exact('retirement-repeat-exact',after,self.capture('retirement-repeated'))
        if backup:
            self.restore_backup(backup)
        else:
            self.recover('retirement-restore-generation',artifact)
        self.exact('retirement-recovered-stage',staged,self.capture('retirement-recovered'))
        self.receipt.update(retirement=retired,exact_retirement_source=True,exact_retirement_recovery=True)
        self.record()
        return staged

    def verify_retiring_owner_shape(self, staged, tables):
        """The removed field may not hide an extra same-number source column."""
        db=self.own_db
        require(self.backend=='mssql','MSSQL physical preimage control only')
        table=tables['Document']
        number=self.receipt['publication']['Document']['allocation']
        extra='_fld'+str(number)+'RetirementControl'
        require(re.fullmatch(r'_document[0-9]+',table,re.I) and re.fullmatch(r'_fld[0-9]+RetirementControl',extra),'unbound retirement column control')
        require(all(extra.lower() not in row for row in REF.rows(staged,table)),'control column already exists')
        added=False
        try:
            self.custody('retirement-shape-corrupt-custody',db)
            self.ms('retirement-shape-corrupt',f'ALTER TABLE [{db.name}].dbo.[{table}] ADD [{extra}] binary(16) NULL;')
            added=True
            corrupt=self.capture('retirement-shape-corrupted')
            require(all(extra.lower() in row for row in REF.rows(corrupt,table)),'column corruption was not observed')
            backup=db.directory/'retirement-shape-control.bak'
            refused=self.config('retirement-shape-refusal',db,'config','apply','--dynamic=disable','--force','--recovery-backup='+str(backup),accepted=None)
            require(refused.returncode!=0,'retirement of a mismatched physical source owner was accepted')
            diagnostic=(refused.stdout+refused.stderr).decode('utf-8','replace').lower()
            require('source columns of retiring owner' in diagnostic or ('column' in diagnostic and 'schema' in diagnostic),'retirement shape refusal was unrelated to physical columns')
            self.exact('retirement-shape-refused-exact',corrupt,self.capture('retirement-shape-refused'))
        finally:
            if added:
                self.custody('retirement-shape-drop-custody',db)
                self.ms('retirement-shape-drop',f'ALTER TABLE [{db.name}].dbo.[{table}] DROP COLUMN [{extra}];')
                self.exact('retirement-shape-control-removed',staged,self.capture('retirement-shape-restored'))
        self.receipt['retirement_source_shape']={'number':number,'refused':True,'exact_preimage':True,'column_removed':True}
        self.record()

    def verify_vacant_guard(self, staged, before):
        """A vacant logical number must not alias an actual unrelated field."""
        require(self.profile=='8.5.1.1529','collision cohort must use the exact reusable-name profile')
        db=self.own_db
        maximum,_,holes=REF.allocation_rows(before)
        number=(holes or [maximum+1])[0]
        relation='autonomy817_field_collision'
        column='_fld'+str(number)+'rref'
        require(not any(name.lower()==relation for name in staged['tables']) and re.fullmatch(r'_fld[0-9]+rref',column),'collision control is not uniquely owned')
        created=False
        try:
            self.custody('collision-create-custody',db)
            if self.backend=='mssql':
                self.ms('collision-create',f'CREATE TABLE [{db.name}].dbo.[{relation}] ([{column}] binary(16) NOT NULL);')
            else:
                self.pg('collision-create',db.name,f'CREATE TABLE public."{relation}" ("{column}" bytea NOT NULL);')
            created=True
            corrupted=self.capture('collision-staged')
            require(any(name.lower()==relation for name in corrupted['tables']),'collision table absent')
            backup=db.directory/'collision.bak' if self.backend=='mssql' else None
            options=['--recovery-backup='+str(backup)] if backup else []
            result=self.config('collision-refusal',db,'config','apply','--dynamic=disable','--force',*options,accepted=None)
            require(result.returncode!=0,'physical field collision was accepted')
            diagnostic=(result.stdout+result.stderr).decode('utf-8','replace').lower()
            require(('vacant field number' in diagnostic),'refusal did not reach physical vacancy guard')
            self.exact('collision-refusal-unchanged',corrupted,self.capture('collision-refused'))
        finally:
            if created:
                self.custody('collision-drop-custody',db)
                if self.backend=='mssql':
                    self.ms('collision-drop',f'DROP TABLE [{db.name}].dbo.[{relation}];')
                else:
                    self.pg('collision-drop',db.name,f'DROP TABLE public."{relation}";')
                self.exact('collision-cleanup-exact',staged,self.capture('collision-cleaned'))
        self.receipt['physical_collision']={'number':number,'refused':True,'exact_preimage':True,'relation_removed':True}
        self.record()

    def delayed_reallocation(self, source, original_ids, tables, artifacts, staged):
        """After actual deletion recovery, exercise allocate/evict/reuse in one DB."""
        db=self.own_db
        old_retired={(str(identity),'Fld',self.receipt['publication'][kind]['allocation']) for kind,_,_,_,identity,_ in OWNERS}
        # Recovery restored the exact staged removal. Reapply it before
        # attempting any new field allocation; the original values are still
        # present in the recovered preimage until this publication.
        reapply_backup=db.directory/'retirement-reapply.bak' if self.backend=='mssql' else None
        self.structural_apply('retirement-reapply',staged,reapply_backup)
        current=self.capture('retirement-reapplied')
        require(SQL.stage_empty(current) and old_retired<=set(REF.allocation_rows(current)[1]),'replayed retirement lost historical ledger')
        current_source=source
        current_ids=original_ids
        for sequence in (1,2):
            label='reallocation-'+str(sequence)
            specs=subsequent_specs(sequence)
            pk={kind:self.owner_primary(label+'-pk-before-'+kind,table) for kind,table in tables.items()}
            edited=edit_source(self.profile,current_source,specs)
            authored=self.run/(label+'-source')
            REF.write_tree(authored,edited)
            self.import_source(label+'-import',authored)
            staged=self.capture(label+'-staged')
            self.stage_change(label+'-only-stage',current,staged)
            backup=db.directory/(label+'.bak') if self.backend=='mssql' else None
            previous=set(artifacts.iterdir()) if artifacts.is_dir() else set()
            self.structural_apply(label+'-apply',staged,backup)
            artifact=None
            if not backup:
                created=set(artifacts.iterdir())-previous
                require(len(created)==1,'missing sole subsequent generation recovery artifact')
                artifact=next(iter(created))
            after=self.capture(label+'-applied')
            retire=old_retired if sequence==1 and self.profile=='8.5.1.1529' else ()
            proof=self.verify_published(current,after,tables,pk,current_source,specs,retire,label)
            if sequence==2:
                allocated={fact['allocation'] for fact in proof.values()}
                retired_numbers={entry[2] for entry in old_retired}
                require(allocated==retired_numbers if self.profile=='8.5.1.1529' else not allocated&retired_numbers,'delayed reuse/append-only behavior differs')
            out=self.run/(label+'-export')
            self.export(label+'-export',out)
            require(REF.source_tree(out)==edited,'subsequent canonical owner XML differs')
            ids,_=OWN.dump_info((out/'ConfigDumpInfo.xml').read_bytes(),self.profile)
            added={kind+'.CovTemplate.Attribute.'+name:str(identity) for kind,_,_,name,identity,_ in specs}
            require(all(ids.get(k)==v for k,v in current_ids.items()) and set(ids)-set(current_ids)==set(added) and all(ids[k][0]==v for k,v in added.items()),'subsequent metadata identity differs')
            self.apply(label+'-repeat',after)
            self.exact(label+'-repeat-exact',after,self.capture(label+'-repeated'))
            if sequence==2:
                if backup:
                    self.restore_backup(backup,prefix='reallocation-final')
                else:
                    self.recover(label+'-restore-generation',artifact)
                self.exact(label+'-recovered',staged,self.capture(label+'-recovered-stage'))
            current=after
            current_source=edited
            current_ids=ids
        self.receipt.update(delayed_allocation=True,exact_delayed_recovery=True)
        self.record()

    def run_case(self):
        db=self.own_db
        authored=self.run/'initial-source'
        REF.write_tree(authored,REF.initial_source(self.profile))
        self.create(db)
        self.config('create',db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',authored)
        self.apply('initial-apply',self.capture('initial-staged'))
        init=self.capture('initial-applied')
        orig=self.run/'baseline-export'
        self.export('baseline-export',orig)
        source=REF.source_tree(orig)
        tables={kind:REF.relation(init,'_'+allocation+str(PG.allocation(init,REF.metadata_id(source,kind,path),allocation))) for kind,path,allocation,*_ in OWNERS}
        self.seed_owners(tables['Document'],tables['ExchangePlan'])
        before=self.capture('populated-before')
        pk={kind:self.owner_primary('original-pk-'+kind,table) for kind,table in tables.items()}
        edited=edit_source(self.profile,source)
        updated=self.run/'updated-source'
        REF.write_tree(updated,edited)
        self.import_source('edit-import',updated)
        staged=self.capture('edit-staged')
        self.stage_change('only-stage',before,staged)
        if self.args.retire_fields and self.profile=='8.5.1.1529':
            self.verify_vacant_guard(staged,before)
        backup=db.directory/'preimage.bak' if self.backend=='mssql' else None
        artifacts=self.run/'candidate-data/config-apply-recovery'
        previous=set(artifacts.iterdir()) if artifacts.is_dir() else set()
        self.structural_apply('edit-apply',staged,backup)
        artifact=None
        if not backup:
            created=set(artifacts.iterdir())-previous
            require(len(created)==1,'missing sole generation recovery artifact')
            artifact=next(iter(created))
        after=self.capture('edited-applied')
        self.verify_published(before,after,tables,pk,source)
        out=self.run/'edited-export'
        self.export('edited-export',out)
        require(REF.source_tree(out)==edited,'canonical owner edit export differs')
        old_ids,_=OWN.dump_info((orig/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        new_ids,_=OWN.dump_info((out/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        require(all(new_ids.get(k)==v for k,v in old_ids.items()),'retained metadata identity changed')
        added={kind+'.CovTemplate.Attribute.'+name:str(identity) for kind,_,_,name,identity,_ in OWNERS}
        require(set(new_ids)-set(old_ids)==set(added) and all(new_ids[k][0]==v for k,v in added.items()),'new owner identities differ')
        self.apply('repeat',after)
        self.exact('repeat-exact',after,self.capture('repeated'))
        if self.args.retire_fields:
            retirement_stage=self.retire_fields(source,old_ids,tables,artifacts)
            self.delayed_reallocation(source,old_ids,tables,artifacts,retirement_stage)
        else:
            if backup:
                self.restore_backup(backup)
            else:
                self.recover('restore-generation',artifact)
            self.exact('recovered-stage',staged,self.capture('recovered'))
        self.receipt.update(success=True,native_invocations=0,exact_source=True,exact_recovery=True)
        self.record()


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary',required=True,type=Path);p.add_argument('--binary-sha256',required=True);p.add_argument('--commit',required=True)
    p.add_argument('--backend',choices=('mssql','postgres','all'),default='all');p.add_argument('--profile',action='append',choices=REF.PROFILES)
    p.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'));p.add_argument('--execute',action='store_true');p.add_argument('--confirm-owned-targets',action='store_true')
    p.add_argument('--retire-fields',action='store_true',help='seed and retire own reference fields; check delayed allocation, physical collisions and exact recovery')
    args=p.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed binary differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))};env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    pin=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pin)==4 and pin[:2]==['160000','commit'] and subprocess.check_output(['git','-C',str(REPO/'tests/fixtures/1c-fixtures'),'rev-parse','HEAD'],text=True,timeout=30).strip()==pin[2],'fixture pin differs')
    backends=('mssql','postgres') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file(),'MSSQL custody tool unavailable');args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items():require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    else:args.sqlcmd=None
    if 'postgres' in backends:require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    args.native27=args.native85=args.binary
    profiles=args.profile or REF.PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    plans={profile:HELPER.hashes(REF.initial_source(profile)) for profile in profiles}
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+3*SQL.GIB
    print(json.dumps({'cases':len(profiles)*len(backends),'owners':len(OWNERS),'native_invocations':0,'eligible':eligible}),flush=True)
    if not args.execute:return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-reference-owners-sql-'+uuid.uuid4().hex);root.mkdir();print(root,flush=True)
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),'fixture_commit':pin[2],'native_invocations':0,'scope':'owner-retirement' if args.retire_fields else 'owner-addition','complete':False,'cases':[]};SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        for backend in backends:
            case=Case(args,root,backend,(profile,'owner-fields',REPO,REPO,{'source':plans[profile]},{'source':plans[profile]},None))
            try:case.run_case()
            except Exception as error:case.receipt.update(success=False,error=str(error));case.record()
            finally:case.cleanup()
            manifest['cases'].append({'profile':profile,'backend':backend,'success':case.receipt.get('success',False),'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],'receipt_sha256':HELPER.sha(case.run/'manifest.json')});SQL.save(root/'manifest.json',manifest)
            if not OWN.cleanup_complete(case.receipt):print('cleanup incomplete; stopping',root/'manifest.json',flush=True);return 1
    manifest['complete']=True;SQL.save(root/'manifest.json',manifest);print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
