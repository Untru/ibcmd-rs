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


def edit_source(profile, source):
    public = REPO / f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native'
    donor = (public/'Catalogs/CovBindingProducts.xml').read_bytes()
    blocks = re.findall(rb'<Attribute uuid="70c725c6-f28c-5078-aa6a-9abe0eac6aae">.*?</Attribute>', donor, re.S)
    require(len(blocks)==1, 'attribute public donor differs')
    result = dict(source)
    for _, path, _, name, identity, target in OWNERS:
        original = source[path]
        eol = b'\r\n' if b'\r\n' in original else b'\n'
        attr = blocks[0].replace(b'\r\n', b'\n').replace(b'\n', eol)
        attr = HELPER.replace(attr,'70c725c6-f28c-5078-aa6a-9abe0eac6aae',str(identity),'new attribute identity')
        attr = HELPER.replace(attr,'<Name>UnitOfMeasure</Name>',f'<Name>{name}</Name>','new attribute name')
        attr = HELPER.replace(attr,'cfg:CatalogRef.CovBindingUnits','cfg:'+target,'reference target')
        attr = re.sub(rb'(?m)^\s*<Use>ForItem</Use>\r?\n', b'', attr)
        require(b'<Use>' not in attr and original.count(b'<ChildObjects/>')==1, 'plain owner donor framing differs')
        result[path] = original.replace(b'<ChildObjects/>', b'<ChildObjects>'+eol+b'\t\t\t'+attr+eol+b'\t\t</ChildObjects>')
    return result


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

    def verify_published(self,before,after,tables,pk_before,source):
        require(SQL.stage_empty(after),'ConfigSave remains after publication')
        delta=SQL.differences(before,after)
        hosts={t.lower() for t in tables.values()}
        require({name.lower() for name in delta['nonservice_tables_changed']} <= hosts|{'dbschema','schemastorage'},'unrelated nonservice table changed')
        require(other_catalog(before['catalog'],hosts)==other_catalog(after['catalog'],hosts),'unrelated physical catalog changed')
        old_max,old_entries,holes=REF.allocation_rows(before)
        new_max,new_entries,_=REF.allocation_rows(after)
        numbers=((holes if self.profile=='8.5.1.1529' else [])+list(range(old_max+1,old_max+3)))[:2]
        expected=[(str(spec[4]),'Fld',num) for spec,num in zip(OWNERS,numbers,strict=True)]
        require(set(new_entries)==set(old_entries)|set(expected) and new_max==max(old_max,*numbers),'owner global allocation differs')
        proof={}
        for (kind,path,_,name,identity,target),number in zip(OWNERS,numbers,strict=True):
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
            pk_after=self.owner_primary('edited-pk-'+kind,table)
            require(self.owner_indexes(old_def['indexes'],table,pk_before[kind])==self.owner_indexes(new_def['indexes'],table,pk_after),'owner secondary indexes differ')
            prop=xdto(after,kind).get(name,{})
            require(prop.get('type','').split(':')[-1]==target and 'lowerBound' not in prop,'owner XDTO property differs')
            owner=REF.metadata_id(source,kind,path)
            registry=SQL.registry_plain(after).decode('utf-8-sig')
            require(len(re.findall(re.escape(str(identity))+r',\s*'+re.escape(str(owner))+r',\s*\d+,\s*"'+re.escape(name)+r'"',registry,re.I))==1,'registry attribute is not bound to exact owner')
            proof[kind]={'rows':len(current),'allocation':number,'empty_reference':True,'xdto_and_registry':True}
        self.receipt['publication']=proof
        self.record()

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
            self.retire_fields(source,old_ids,tables,artifacts)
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
    p.add_argument('--retire-fields',action='store_true',help='seed and remove the added own reference fields, verify exact recovery of the removal')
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
