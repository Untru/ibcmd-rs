"""Own-only retained Enum order control on a disposable SQL Server database.

Shares the generated source and custody control with the PostgreSQL runner.
Tests the actual CLI, complete catalog, all unrelated data, stale preimage
refusal and the inverse source transition; no platform runtime registration.
"""
import argparse
import base64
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
SPEC = importlib.util.spec_from_file_location('enum_source',Path(__file__).with_name('own-enum-order-sql.py'))
PG = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PG)
OWN, SQL, LAB, HELPER = PG.OWN, PG.SQL, PG.LAB, PG.HELPER
REPO, PROFILES, IDS = PG.REPO, PG.PROFILES, PG.IDS
require, source_tree, write_tree = PG.require, PG.source_tree, PG.write_tree
CATALOG_ID=uuid.UUID(int=0x11000)
CATALOG_ATTRIBUTE=uuid.UUID(int=0x11020)


def reduction_source(profile):
    result=PG.reduction_source(profile)
    path=REPO/f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native/Catalogs/CovBindingProducts.xml'
    data=PG.cloned_descriptor(path.read_bytes(),'Catalog','CovBindingProducts','EnumReferenceCatalog',CATALOG_ID)
    data=HELPER.replace(data,'<Attribute uuid="70c725c6-f28c-5078-aa6a-9abe0eac6aae">',f'<Attribute uuid="{CATALOG_ATTRIBUTE}">','catalog field identity')
    data=HELPER.replace(data,'<Name>UnitOfMeasure</Name>','<Name>SelectedValue</Name>','catalog field name')
    data=HELPER.replace(data,'cfg:CatalogRef.CovBindingUnits','cfg:EnumRef.CovTemplate','catalog field type')
    result['Catalogs/EnumReferenceCatalog.xml']=data
    result['Configuration.xml']=HELPER.replace(result['Configuration.xml'],'</ChildObjects>','<Catalog>EnumReferenceCatalog</Catalog></ChildObjects>','catalog declaration')
    return result


def ms_bytes(hex_value):
    require(re.fullmatch(r'[0-9a-f]+',hex_value) and len(hex_value)%2==0,'invalid synthetic binary')
    return {'binary':base64.b64encode(bytes.fromhex(hex_value)).decode('ascii')}


def ms_literal(value):
    require(isinstance(value,dict) and set(value)=={'binary'},'nonbinary fixture value')
    return '0x'+base64.b64decode(value['binary'],validate=True).hex()


class Case(PG.Case):
    def check_order(self,label,snapshot,ids):
        tables=[(name,rows) for name,rows in snapshot['tables'].items() if re.fullmatch(r'_enum[0-9]+',name,re.I)]
        require(len(tables)==1,'generated Enum relation census differs')
        name,rows=tables[0]
        actual=[]
        for record in rows:
            row={key.lower():value for key,value in record.items()}
            require(set(row)=={'_idrref','_enumorder'},'generated Enum columns differ')
            order=row['_enumorder']
            order=Decimal(order['$exact_decimal'] if isinstance(order,dict) else order)
            require(order==int(order) and isinstance(row['_idrref'],dict),'invalid generated order row')
            reference='\\x'+base64.b64decode(row['_idrref']['binary'],validate=True).hex()
            actual.append((int(order),reference))
        expected=list(enumerate(map(PG.reference,ids)))
        actual.sort()
        self.receipt[label]={'table':name,'rows':actual,'exact':actual==expected}
        self.record()
        require(actual==expected,label+': generated reference/ordinal differs')
        return name

    def update_ordinal(self,label,table,old,new):
        db=self.own_db
        require(re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}',db.name) and re.fullmatch(r'_enum[0-9]+',table,re.I) and (old,new) in ((0,10),(10,0)),'unbound generated DB/test row')
        self.custody(label+'-control-custody',db)
        count=self.ms(label,f"SET NOCOUNT ON; UPDATE [{db.name}].dbo.[{table}] SET [_EnumOrder]={new} WHERE [_EnumOrder]={old}; SELECT @@ROWCOUNT;")
        require(count=='1','ordinal control did not affect exactly one generated row')

    def set_control_reference(self,label,added):
        db=self.own_db
        require(re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}',db.name),'unowned control database')
        self.custody(label+'-custody',db)
        value='0x'+PG.reference(PG.ADDED_ID)[2:] if added else 'NULL'
        count=self.ms(label,f'SET NOCOUNT ON; UPDATE [{db.name}].dbo.ibcmd817_enum_control SET rref={value} WHERE id=5; SELECT @@ROWCOUNT;')
        require(count=='1','unrelated reference control did not match one row')

    def recover(self,label,artifact,accepted=(0,)):
        db=self.own_db
        self.custody(label+'-custody',db)
        artifact=artifact.resolve(strict=True)
        require(artifact.parent==(self.temp/'ibcmd-rs/config-apply-recovery').resolve(strict=True),'recovery artifact outside owned case')
        OWN.path_identity(artifact)
        manifest=json.loads((artifact/'enum-order-runtime.json').read_text(encoding='utf8'))
        confirmed=json.loads((artifact/'enum-order-commit-confirmed.json').read_text(encoding='utf8'))
        script=artifact/'enum-order-restore.sql'
        OWN.path_identity(script)
        require(manifest['database']==db.name and manifest['kind']=='sqlserver_retained_enum_order' and manifest['state']=='sealed_before_commit'
                and manifest['includes_preimage_bytes'] is True and confirmed['state']=='commit_confirmed'
                and HELPER.sha(script)==manifest['restore_sql_sha256'],'unsealed or mismatched recovery artifact')
        sql=script.read_text(encoding='utf8')
        require(re.findall(r'(?im)^\s*USE\s+\[([^\]]+)\]\s*;',sql)==[db.name] and not re.search(r'(?m)^\s*(?::|!!)',sql),'restore SQL scope differs from disposable database')
        self.receipt['recovery_artifact']={'manifest_sha256':HELPER.sha(artifact/'enum-order-runtime.json'),'restore_sha256':HELPER.sha(script),'catalog_sha256':manifest['catalog_sha256']}
        self.record()
        return self.call(label,[self.args.sqlcmd,'-S','localhost','-E','-C','-b','-d',db.name,'-f','65001','-i',script],accepted=accepted)

    def run_case(self):
        db=self.own_db
        source=self.run/'initial-source'
        write_tree(source,PG.initial_source(self.profile))
        self.create(db)
        self.config('own-create',db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',source)
        self.apply('initial-apply',self.capture('initial-staged'))
        self.custody('control-custody',db)
        require(re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}',db.name),'unowned control database')
        self.ms('unrelated-control',f"SET NOCOUNT ON; USE [{db.name}]; CREATE TABLE dbo.ibcmd817_enum_control(id int NOT NULL PRIMARY KEY, rref varbinary(16) NULL); INSERT INTO dbo.ibcmd817_enum_control VALUES(5,NULL);")
        before=self.capture('initial-applied')
        table=self.check_order('initial-order',before,IDS)
        require(SQL.stage_empty(before),'initial stage not empty')
        baseline=self.run/'initial-export'
        self.export('initial-export',baseline)
        original=source_tree(baseline)
        old_ids,_=OWN.dump_info((baseline/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        updated=PG.reorder(original,self.args.addition)
        target=self.run/'reordered-source'
        write_tree(target,updated)
        self.import_source('reordered-import',target)
        staged=self.capture('reordered-staged')
        self.stage_change('only-stage',before,staged)
        recovery_root=self.temp/'ibcmd-rs/config-apply-recovery'
        artifacts=set(recovery_root.iterdir())
        self.apply('reorder-apply',staged)
        new=set(recovery_root.iterdir())-artifacts
        require(len(new)==1 and next(iter(new)).is_dir(),'missing sealed Enum recovery artifact')
        artifact=next(iter(new))
        after=self.capture('reordered-applied')
        delta=SQL.differences(before,after)
        self.receipt['publication']=delta
        require(delta['catalog_equal'] and delta['nonservice_tables_changed']==[table] and SQL.stage_empty(after),'reorder changed unrelated data/schema or left stage')
        self.check_order('reordered-order',after,PG.target_ids(self.args.addition))
        require(SQL.dbnames_payloads(before)==SQL.dbnames_payloads(after),'DBNames changed')
        require(all(SQL.param_plain(before,name)!=SQL.param_plain(after,name) for name in (SQL.REGISTRY,PG.XDTO)),'Registry/XDTO not both updated')
        output=self.run/'reordered-export'
        self.export('reordered-export',output)
        ids,_=OWN.dump_info((output/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        require(source_tree(output)==updated and ids==PG.target_identity_census(old_ids,self.args.addition),'reordered source or identity census differs')
        self.update_ordinal('drift-postimage',table,0,10)
        drift=self.capture('drift-postimage')
        require(self.recover('refuse-drifted-recovery',artifact,None).returncode!=0,'drifted recovery admitted')
        self.exact('drifted-recovery-unchanged',drift,self.capture('drift-recovery-refused'))
        self.update_ordinal('restore-postimage',table,10,0)
        self.exact('clean-postimage-exact',after,self.capture('clean-postimage'))
        if self.args.addition:
            self.set_control_reference('introduce-added-reference',True)
            drift=self.capture('referenced-addition')
            require(self.recover('refuse-referenced-addition',artifact,None).returncode!=0,'recovery deleted a subsequently referenced value')
            self.exact('referenced-recovery-unchanged',drift,self.capture('reference-refusal'))
            self.set_control_reference('remove-control-reference',False)
            self.exact('exact-unrelated-postimage-restored',after,self.capture('clean-reference-control'))
        self.recover('recover-order',artifact)
        self.exact('complete-recovery',staged,self.capture('recovered-stage'))
        require(self.recover('refuse-repeat-recovery',artifact,None).returncode!=0,'already recovered postimage admitted')
        self.exact('repeat-recovery-unchanged',staged,self.capture('repeat-recovery-refused'))
        self.apply('reapply-order',staged)
        fresh=self.capture('reapplied')
        self.check_order('reapplied-order',fresh,PG.target_ids(self.args.addition))
        self.apply('repeat-order',fresh)
        self.exact('repeat-noop',fresh,self.capture('repeat-snapshot'))
        if self.args.addition:
            self.receipt.update(success=True,source_identity_sha256=OWN.identity_digest(ids),native_invocations=0,scenario='addition')
            self.record()
            return
        self.import_source('inverse-import',baseline)
        pending=self.capture('inverse-staged')
        self.stage_change('inverse-only-stage',fresh,pending)
        self.update_ordinal('drift-active',table,0,10)
        drift=self.capture('drift-active')
        artifacts=set(recovery_root.iterdir())
        refused=self.config('refuse-stale-order',db,'config','apply','--dynamic=disable','--force',accepted=None)
        require(refused.returncode!=0 and set(recovery_root.iterdir())==artifacts,'stale preimage admitted or artifact created')
        self.exact('stale-apply-unchanged',drift,self.capture('stale-apply-refused'))
        self.update_ordinal('restore-active',table,10,0)
        self.exact('exact-preimage-restored',pending,self.capture('clean-active'))
        self.apply('inverse-order',pending)
        inverse=self.capture('inverse-applied')
        self.check_order('inverse-order',inverse,IDS)
        require(SQL.differences(before,inverse)['catalog_equal'] and not SQL.differences(before,inverse)['nonservice_tables_changed'],'inverse changed unrelated data/schema')
        require(all(SQL.param_plain(before,name)==SQL.param_plain(inverse,name) for name in (SQL.REGISTRY,PG.XDTO)) and SQL.dbnames_payloads(before)==SQL.dbnames_payloads(inverse),'inverse caches/DBNames differ')
        final=self.run/'inverse-export'
        self.export('inverse-export',final)
        ids,_=OWN.dump_info((final/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        require(source_tree(final)==original and ids==old_ids and SQL.stage_empty(inverse),'inverse source/identities/stage differs')
        self.receipt.update(success=True,source_identity_sha256=OWN.identity_digest(ids),native_invocations=0)
        self.record()


class SwitchProbe(Case):
    """Measure the database engine's reversible physical copy primitive.

    A private holding relation receives original allocations while the
    public object is kept in place; recovery must restore original
    rowversion bytes, not try to assign the generated physical column.
    """
    def run_case(self):
        db=self.own_db
        self.create(db)
        self.custody('switch-probe-custody',db)
        require(re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}',db.name),'unowned switch probe database')
        sql=f"""USE [{db.name}]; SET NOCOUNT ON; SET XACT_ABORT ON;
EXEC(N'CREATE SCHEMA ibcmd_switch_witness AUTHORIZATION dbo');
CREATE TABLE dbo.ibcmd_switch_public(id binary(16) NOT NULL PRIMARY KEY WITH(ALLOW_PAGE_LOCKS=OFF), ref binary(16) NOT NULL, flag binary(1) NOT NULL, version rowversion NOT NULL);
CREATE TABLE ibcmd_switch_witness.ibcmd_switch_retained(id binary(16) NOT NULL PRIMARY KEY WITH(ALLOW_PAGE_LOCKS=OFF), ref binary(16) NOT NULL, flag binary(1) NOT NULL, version rowversion NOT NULL);
CREATE INDEX probe_ref ON dbo.ibcmd_switch_public(ref,id) WITH(ALLOW_PAGE_LOCKS=OFF);
CREATE INDEX probe_ref ON ibcmd_switch_witness.ibcmd_switch_retained(ref,id) WITH(ALLOW_PAGE_LOCKS=OFF);
ALTER TABLE dbo.ibcmd_switch_public SET(LOCK_ESCALATION=DISABLE);
ALTER TABLE ibcmd_switch_witness.ibcmd_switch_retained SET(LOCK_ESCALATION=DISABLE);
INSERT dbo.ibcmd_switch_public(id,ref,flag) VALUES(CONVERT(binary(16),1),CONVERT(binary(16),3),0x01),(CONVERT(binary(16),2),CONVERT(binary(16),4),0x00);
DECLARE @oid int=OBJECT_ID(N'dbo.ibcmd_switch_public'),@modified datetime=(SELECT modify_date FROM sys.tables WHERE object_id=OBJECT_ID(N'dbo.ibcmd_switch_public'));
DECLARE @before TABLE(id binary(16),ref binary(16),flag binary(1),version binary(8));
INSERT @before SELECT id,ref,flag,version FROM dbo.ibcmd_switch_public;
DECLARE @parts TABLE(index_id int, partition_id bigint,hobt_id bigint);
INSERT @parts SELECT index_id,partition_id,hobt_id FROM sys.partitions WHERE object_id=@oid;
BEGIN TRANSACTION;
ALTER TABLE dbo.ibcmd_switch_public SWITCH TO ibcmd_switch_witness.ibcmd_switch_retained;
IF EXISTS(SELECT 1 FROM dbo.ibcmd_switch_public) OR OBJECT_ID(N'dbo.ibcmd_switch_public')<>@oid THROW 57304,'public relation identity/empty state differs',1;
IF EXISTS(SELECT * FROM @before EXCEPT SELECT id,ref,flag,version FROM ibcmd_switch_witness.ibcmd_switch_retained) OR (SELECT COUNT_BIG(*) FROM ibcmd_switch_witness.ibcmd_switch_retained)<>2 THROW 57304,'original rowversion bytes changed in retained allocation',1;
INSERT dbo.ibcmd_switch_public(id,ref,flag) SELECT id,CASE WHEN ref=CONVERT(binary(16),3) THEN CONVERT(binary(16),0) ELSE ref END,flag FROM ibcmd_switch_witness.ibcmd_switch_retained;
IF (SELECT COUNT_BIG(*) FROM dbo.ibcmd_switch_public)<>2 OR NOT EXISTS(SELECT 1 FROM dbo.ibcmd_switch_public WHERE id=CONVERT(binary(16),1) AND ref=CONVERT(binary(16),0) AND flag=0x01) OR EXISTS(SELECT 1 FROM dbo.ibcmd_switch_public p JOIN @before b ON p.id=b.id AND p.version=b.version) THROW 57304,'new version/mapped data differs',1;
COMMIT TRANSACTION;
BEGIN TRANSACTION;
DELETE FROM dbo.ibcmd_switch_public;
ALTER TABLE ibcmd_switch_witness.ibcmd_switch_retained SWITCH TO dbo.ibcmd_switch_public;
IF OBJECT_ID(N'dbo.ibcmd_switch_public')<>@oid OR EXISTS(SELECT 1 FROM ibcmd_switch_witness.ibcmd_switch_retained) OR EXISTS(SELECT * FROM @before EXCEPT SELECT id,ref,flag,version FROM dbo.ibcmd_switch_public) OR (SELECT COUNT_BIG(*) FROM dbo.ibcmd_switch_public)<>2 THROW 57304,'original data, rowversion or table identity not restored',1;
DECLARE @partitions bit=CASE WHEN EXISTS(SELECT * FROM @parts EXCEPT SELECT index_id,partition_id,hobt_id FROM sys.partitions WHERE object_id=@oid) THEN 0 ELSE 1 END;
DECLARE @date bit=CASE WHEN (SELECT modify_date FROM sys.tables WHERE object_id=@oid)=@modified THEN 1 ELSE 0 END;
DROP TABLE ibcmd_switch_witness.ibcmd_switch_retained;
DROP SCHEMA ibcmd_switch_witness;
COMMIT TRANSACTION;
SELECT CONCAT('SWITCH_PROBE|1|1|',@partitions,'|',@date);"""
        output=self.ms('switch-rowversion-probe',sql)
        matches=re.findall(r'SWITCH_PROBE\|1\|1\|([01])\|([01])',output)
        require(len(matches)==1,'missing exact switch proof')
        self.receipt.update(success=True,scenario='switch-probe',native_invocations=0,original_rows_and_rowversions=True,public_object_identity=True,original_partition_and_hobt_identity=matches[0][0]=='1',original_modify_date=matches[0][1]=='1')
        self.record()


class ReductionCase(Case):
    def snapshot(self,label,db):
        self.custody(label+'-custody',db)
        raw=db.directory/(label+'-rows.json')
        catalog=db.directory/(label+'-catalog.json')
        self.call(label+'-rows',[SQL.PS,'-NoProfile','-NonInteractive','-File',REPO/'tools/own-enum-mssql-dbo-snapshot.ps1','-Database',db.name,'-Directory',db.directory,'-Output',raw],hash_only=True)
        self.call(label+'-catalog',[SQL.PS,'-NoProfile','-NonInteractive','-File',LAB/'sql-additional-index-catalog.ps1','-Database',db.name,'-Directory',db.directory,'-Output',catalog],hash_only=True)
        result=SQL.mssql_snapshot(SQL.read_json(raw.read_text(encoding='utf-8-sig')),SQL.read_json(catalog.read_text(encoding='utf-8-sig')))
        path=self.run/(label+'.snapshot.json')
        SQL.save(path,result)
        self.receipt['snapshots'][label]=HELPER.sha(path)
        self.record()
        return result

    def change_constant(self,label,table,updates,schema='dbo'):
        require(re.fullmatch(r'_const[0-9]+',table,re.I) and updates,'unbound constant fixture')
        require(schema=='dbo' or re.fullmatch(r'ibcmd_enum_recovery_[0-9a-f]{32}',schema),'unbound holding schema')
        require(all(re.fullmatch(r'_fld[0-9]+(?:_?[a-z]+)?',column,re.I) for column in updates),'unbound fixture column')
        self.custody(label+'-custody',self.own_db)
        assignments=','.join(f'[{column}]={ms_literal(value)}' for column,value in updates.items())
        count=self.ms(label,f'SET NOCOUNT ON; UPDATE [{self.own_db.name}].[{schema}].[{table}] SET {assignments}; SELECT @@ROWCOUNT;')
        require(count=='1','constant seed did not affect exactly one record')

    def physical(self,label,tables):
        self.custody(label+'-custody',self.own_db)
        require(all(re.fullmatch(r'_(?:const|reference|enum)[0-9]+',name,re.I) for name in tables),'unbound fixture relation')
        names=','.join("N'"+name+"'" for name in tables)
        db=self.own_db.name
        raw=self.ms(label,f"SET NOCOUNT ON; SELECT CONCAT(t.name,'|',t.object_id,'|',p.index_id,'|',p.partition_id,'|',p.hobt_id) FROM [{db}].sys.tables t JOIN [{db}].sys.partitions p ON p.object_id=t.object_id JOIN [{db}].sys.schemas s ON s.schema_id=t.schema_id WHERE s.name=N'dbo' AND t.name IN ({names}) ORDER BY t.name,p.index_id,p.partition_number;")
        result={}
        for record in raw.splitlines():
            name,*values=record.split('|')
            require(name in tables and len(values)==4 and all(value.isdecimal() for value in values),'invalid physical identity record')
            result.setdefault(name,[]).append(tuple(values))
        require(set(result)==set(tables),'incomplete physical identity census')
        return result

    def artifact_script(self,label,artifact,script_name,hash_name,accepted=(0,)):
        db=self.own_db
        self.custody(label+'-custody',db)
        artifact=artifact.resolve(strict=True)
        require(artifact.parent==(self.temp/'ibcmd-rs/config-apply-recovery').resolve(strict=True),'recovery artifact outside owned case')
        OWN.path_identity(artifact)
        manifest=json.loads((artifact/'enum-order-runtime.json').read_text(encoding='utf8'))
        confirmed=json.loads((artifact/'enum-order-commit-confirmed.json').read_text(encoding='utf8'))
        script=artifact/script_name
        OWN.path_identity(script)
        require(manifest['database']==db.name and manifest['kind']=='sqlserver_retained_enum_reduction' and manifest['state']=='sealed_before_commit' and manifest['includes_preimage_bytes'] is True and confirmed['state']=='commit_confirmed' and HELPER.sha(script)==manifest[hash_name],'unsealed or mismatched reduction artifact')
        sql=script.read_text(encoding='utf8')
        require(re.findall(r'(?im)^\s*USE\s+\[([^\]]+)\]\s*;',sql)==[db.name] and not re.search(r'(?m)^\s*(?::|!!)',sql),'reduction SQL scope differs from disposable database')
        return self.call(label,[self.args.sqlcmd,'-S','localhost','-E','-C','-b','-d',db.name,'-f','65001','-i',script],accepted=accepted)

    def recover(self,label,artifact,accepted=(0,)):
        return self.artifact_script(label,artifact,'enum-order-restore.sql','restore_sql_sha256',accepted)

    def run_case(self):
        db=self.own_db
        authored=self.run/'initial-source'
        write_tree(authored,reduction_source(self.profile))
        self.create(db)
        self.config('own-create',db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',authored)
        self.apply('initial-apply',self.capture('initial-staged'))
        initial=self.capture('initial-applied')
        enum=PG.allocation(initial,PG.PRIMARY_ENUM_ID,'Enum')
        other=PG.allocation(initial,PG.OTHER_ENUM_ID,'Enum')
        def physical_name(prefix,identity,kind):
            logical=prefix+str(PG.allocation(initial,identity,kind))
            matches=[name for name in initial['tables'] if name.lower()==logical.lower()]
            require(len(matches)==1,'missing fixture relation')
            return matches[0]
        enum_table=physical_name('_Enum',PG.PRIMARY_ENUM_ID,'Enum')
        tables={name:physical_name('_Const',identity,'Const') for name,identity in PG.CONSTANT_IDS.items()}
        catalog_table=physical_name('_Reference',CATALOG_ID,'Reference')
        attr='_Fld'+str(PG.allocation(initial,CATALOG_ATTRIBUTE,'Fld'))+'RRef'
        changed={'Simple','Union','Multiple'} if not self.args.reduction_without_matches else set()
        expected={}; control_columns={}; original_union={}
        for name,table in tables.items():
            rows=initial['tables'][table]
            require(len(rows)==1,'constant must have one initialized row')
            row=dict(rows[0]); updates={}
            for column in row:
                lower=column.lower()
                if lower.endswith('_type'): updates[column]=ms_bytes('02' if name=='Scalar' else '07')
                elif lower.endswith('rtref'): updates[column]=ms_bytes((other if name=='OtherType' else enum).to_bytes(4,'big').hex())
                elif lower.endswith('rref'):
                    value=PG.OTHER_VALUE_ID if name=='OtherType' else (uuid.UUID(int=0) if name=='Scalar' else (IDS[1] if name=='Keep' or self.args.reduction_without_matches else IDS[0]))
                    updates[column]=ms_bytes(PG.reference(value)[2:])
                elif lower.endswith('_l') and name=='Scalar': updates[column]=ms_bytes('01')
                if name=='Union' and lower.endswith('_l'): control_columns['Union']=column
            self.change_constant('seed-'+name,table,updates)
            row.update(updates)
            if name=='Union': original_union=dict(row)
            if name in changed:
                for column in row:
                    lower=column.lower()
                    if lower.endswith('_type'): row[column]=ms_bytes('01')
                    elif lower.endswith('rtref'): row[column]=ms_bytes('00'*4)
                    elif lower.endswith('rref'): row[column]=ms_bytes('00'*16)
            expected[table]=[row]
        require('Union' in control_columns,'missing union scalar control')
        self.custody('catalog-seed-custody',db)
        self.ms('seed-catalog',f"SET NOCOUNT ON; USE [{db.name}]; INSERT dbo.[{catalog_table}]([_IDRRef],[_Marked],[_Code],[_Description],[_PredefinedID],[{attr}]) VALUES(CONVERT(binary(16),1),0x00,N'A',N'Changed',CONVERT(binary(16),0),0x{PG.reference(IDS[1] if self.args.reduction_without_matches else IDS[0])[2:]}),(CONVERT(binary(16),2),0x00,N'B',N'Unchanged',CONVERT(binary(16),0),0x{PG.reference(IDS[1])[2:]});")
        before=self.capture('populated-before')
        public_tables=[*tables.values(),catalog_table,enum_table]
        physical_before=self.physical('physical-before',public_tables)
        baseline=self.run/'initial-export'
        self.export('initial-export',baseline)
        original=source_tree(baseline)
        old_ids,_=OWN.dump_info((baseline/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        updated=PG.reduced(original,self.args.reduction_without_matches)
        target=self.run/'reduced-source'; write_tree(target,updated)
        self.import_source('reduced-import',target)
        staged=self.capture('reduced-staged'); self.stage_change('only-stage',before,staged)
        root=self.temp/'ibcmd-rs/config-apply-recovery'; artifacts=set(root.iterdir())
        self.apply('reduction-apply',staged)
        new=set(root.iterdir())-artifacts; require(len(new)==1,'missing sealed reduction artifact')
        artifact=next(iter(new)); after=self.capture('reduced-applied')
        delta=SQL.differences(before,after)
        expected_changed={enum_table}|{tables[name] for name in changed}|({catalog_table} if changed else set())
        require(delta['catalog_equal'] and set(delta['nonservice_tables_changed'])==expected_changed and SQL.stage_empty(after),'reduction changed unrelated public schema/records')
        require(all(after['tables'][table]==rows for table,rows in expected.items()),'constant migration differs')
        prior_catalog=sorted(before['tables'][catalog_table],key=lambda row:row['_Code'])
        actual_catalog=sorted(after['tables'][catalog_table],key=lambda row:row['_Code'])
        require(len(prior_catalog)==len(actual_catalog)==2,'catalog row census differs')
        for index,(prior,actual) in enumerate(zip(prior_catalog,actual_catalog,strict=True)):
            expected_row=dict(prior)
            if changed:
                require(actual['_Version']!=prior['_Version'],'new generation did not produce a rowversion')
                expected_row['_Version']=actual['_Version']
                if index==0: expected_row[attr]=ms_bytes('00'*16)
            require(actual==expected_row,'typed catalog record changed unexpectedly')
        values=[]
        for row in after['tables'][enum_table]:
            normalized={key.lower():value for key,value in row.items()}; order=normalized['_enumorder']; order=Decimal(order['$exact_decimal'] if isinstance(order,dict) else order)
            values.append((int(order),'\\x'+base64.b64decode(normalized['_idrref']['binary'],validate=True).hex()))
        ids_expected=(IDS[2],PG.ADDED_ID,IDS[1]) if self.args.reduction_without_matches else (IDS[2],IDS[1])
        require(sorted(values)==list(enumerate(map(PG.reference,ids_expected))),'reduced generated order differs')
        require(SQL.dbnames_payloads(before)==SQL.dbnames_payloads(after) and all(SQL.param_plain(before,name)!=SQL.param_plain(after,name) for name in (SQL.REGISTRY,PG.XDTO)),'DBNames/Registry/XDTO differs')
        physical_after=self.physical('physical-after',public_tables)
        require(all(physical_after[table]==physical_before[table] for table in public_tables if table not in expected_changed or table==enum_table),'unrelated allocation changed')
        require(all(physical_after[table][0][0]==physical_before[table][0][0] for table in public_tables),'public object identity changed')
        output=self.run/'reduced-export';self.export('reduced-export',output)
        ids,_=OWN.dump_info((output/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        _,parent,versioned=old_ids.pop('Enum.CovTemplate.EnumValue.Third')
        if not changed: old_ids['Enum.CovTemplate.EnumValue.Fourth']=(str(PG.ADDED_ID),parent,versioned)
        require(source_tree(output)==updated and ids==old_ids,'reduced source or identity census differs')
        journal=json.loads((artifact/'enum-order-runtime.json').read_text(encoding='utf8'))
        schema=journal.get('retained_schema')
        require(bool(schema)==bool(changed),'unexpected retained-generation census')
        if changed:
            require(re.fullmatch(r'ibcmd_enum_recovery_[0-9a-f]{32}',schema),'invalid recovery schema identity')
            self.change_constant('drift-holding',tables['Union'],{control_columns['Union']:ms_bytes('01')},schema)
            require(self.recover('refuse-drifted-holding',artifact,None).returncode!=0,'modified retained original admitted')
            self.exact('private-drift-public-unchanged',after,self.capture('private-drift-refused'))
            self.change_constant('restore-holding',tables['Union'],{control_columns['Union']:original_union[control_columns['Union']]},schema)
        self.recover('recover-reduction',artifact)
        self.exact('complete-recovery',staged,self.capture('recovered-stage'))
        require(self.physical('physical-recovered',public_tables)==physical_before,'original partition or object identities not restored')
        if changed:
            self.change_constant('invalid-inactive',tables['Union'],{control_columns['Union']:ms_bytes('01')})
            invalid=self.capture('invalid-stage');artifacts=set(root.iterdir())
            refused=self.config('refuse-invalid-inactive',db,'config','apply','--dynamic=disable','--force',accepted=None)
            require(refused.returncode!=0 and set(root.iterdir())==artifacts,'invalid inactive field admitted or artifact created')
            self.exact('invalid-inactive-unchanged',invalid,self.capture('invalid-refused'))
            self.change_constant('restore-inactive',tables['Union'],{control_columns['Union']:ms_bytes('00')})
            self.exact('preimage-restored',staged,self.capture('clean-stage'))
        artifacts=set(root.iterdir());self.apply('reapply-reduction',staged)
        fresh=self.capture('reapplied');self.apply('repeat-reduction',fresh);self.exact('repeat-noop',fresh,self.capture('repeat-snapshot'))
        if changed:
            new=set(root.iterdir())-artifacts; require(len(new)==1,'reapply artifact census differs')
            self.change_constant('write-later-data',tables['Union'],{control_columns['Union']:ms_bytes('01')})
            drift=self.capture('later-data'); require(self.recover('refuse-later-data',next(iter(new)),None).returncode!=0,'recovery overwrote later application data')
            self.exact('later-data-preserved',drift,self.capture('later-data-refused'))
            self.artifact_script('finalize-retained',next(iter(new)),'enum-reduction-finalize.sql','finalize_sql_sha256')
            self.exact('finalization-preserves-public',drift,self.capture('finalized'))
        self.receipt.update(success=True,scenario='reduction' if changed else 'reduction-without-matches',converted_tables=len(changed)+bool(changed),publication=delta,native_invocations=0)
        self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--profile',action='append',choices=PROFILES)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    mode=parser.add_mutually_exclusive_group()
    mode.add_argument('--addition',action='store_true')
    mode.add_argument('--switch-probe',action='store_true')
    mode.add_argument('--reduction',action='store_true')
    mode.add_argument('--reduction-without-matches',action='store_true')
    parser.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'))
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    args=parser.parse_args()
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned Windows laboratory required')
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed binary differs')
    env={key:value for key,value in os.environ.items() if not key.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build identity differs')
    pin=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pin)==4 and pin[:2]==['160000','commit'],'fixture pin unavailable')
    require(subprocess.check_output(['git','-C',str(REPO/'tests/fixtures/1c-fixtures'),'rev-parse','HEAD'],text=True,timeout=30).strip()==pin[2],'fixture checkout differs')
    require(args.sqlcmd and args.sqlcmd.is_file() and SQL.PS.is_file(),'MSSQL custody tools unavailable')
    args.sqlcmd=args.sqlcmd.resolve(strict=True)
    for name,digest in SQL.SQL_HELPERS.items():
        require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    args.native27=args.native85=args.binary
    profiles=args.profile or (PROFILES[:1] if args.switch_probe else PROFILES)
    require(len(set(profiles))==len(profiles),'duplicate profile')
    reduction=args.reduction or args.reduction_without_matches
    plans={profile:HELPER.hashes((reduction_source if reduction else PG.initial_source)(profile)) for profile in profiles}
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+3*SQL.GIB
    print(json.dumps({'native_invocations':0,'profiles':profiles,'fixture_commit':pin[2],'eligible':eligible,'execute':args.execute}),flush=True)
    if not args.execute:return 0
    require(args.confirm_owned_targets and eligible,'owned target confirmation and reserve required')
    root=LAB/('own-enum-order-mssql-'+uuid.uuid4().hex);root.mkdir()
    scenario='switch-probe' if args.switch_probe else ('reduction-without-matches' if args.reduction_without_matches else ('reduction' if args.reduction else ('addition' if args.addition else 'permutation')))
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),'source_runner_sha256':HELPER.sha(Path(PG.__file__)),'fixture_commit':pin[2],'native_invocations':0,'scenario':scenario,'complete':False,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    print(root,flush=True)
    for profile in profiles:
        case=(SwitchProbe if args.switch_probe else (ReductionCase if reduction else Case))(args,root,'mssql',(profile,scenario,REPO,REPO,{'source':plans[profile]},{'source':plans[profile]},None))
        try:case.run_case()
        except Exception as error:
            case.receipt.update(success=False,error=str(error));case.record()
        finally:case.cleanup()
        manifest['cases'].append({'profile':profile,'success':case.receipt.get('success',False),'error':case.receipt.get('error'),'cleanup':case.receipt['cleanup'],'receipt_sha256':HELPER.sha(case.run/'manifest.json')})
        SQL.save(root/'manifest.json',manifest)
        if not OWN.cleanup_complete(case.receipt):
            print('cleanup not verified; stopping cases',root/'manifest.json',flush=True);return 1
    manifest['complete']=True;SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
