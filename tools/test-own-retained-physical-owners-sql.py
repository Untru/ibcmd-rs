"""In-memory checks for the own-only retained physical SQL matrix."""
import importlib.util
import base64
from pathlib import Path
import sys
import tempfile
import unittest
import uuid
import zlib
from copy import deepcopy
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'physical_owners',Path(__file__).with_name('own-retained-physical-owners-sql.py'))
RUNNER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RUNNER)


def relations():
    return dict(zip(
        [owner[0] for owner in RUNNER.OWNERS]+['LeadingCK','DisplacedCK','Displacement','RoutePoints','Catalog'],
        ['_chrc53','_acc54','_ckinds55','_bpr56','_task57','_ckinds55_leadingck',
         '_ckinds55_displacedck','_ckindsdn58','_bprpoints59','_reference60'],
        strict=True))


class Controls(unittest.TestCase):
    def test_postgres_custody_binds_identity_and_default_occupancy(self):
        row={'oid':'15289','tablespace':'1663','occupied':['1663']}
        bound=RUNNER.pg_db_identity([row], '1663')
        self.assertEqual(bound,'15289')
        for mutation in ({'tablespace':'8000'}, {'occupied':['1663','8000']}, {'occupied':[]}, {'oid':'0'}):
            with self.assertRaises(RuntimeError):
                RUNNER.pg_db_identity([{**row,**mutation}], '1663')
        with self.assertRaises(RuntimeError):
            RUNNER.pg_db_identity([row,row], '1663')

    def test_mssql_custody_identity_requires_one_exact_created_database(self):
        identity=RUNNER.ms_db_identity('42|2026-12-05T17:03:59.123')
        self.assertEqual(identity,(42,'2026-12-05T17:03:59.123'))
        for text in ('','0|2026-12-05T17:03:59.123','42|invalid',
                      '42|2026-12-05T17:03:59.123\n43|2026-12-05T17:03:59.123'):
            with self.assertRaises(RuntimeError):
                RUNNER.ms_db_identity(text)

    def test_path_custody_refuses_changed_ancestor_and_outside_lab(self):
        lab=Path('F:/synthetic-lab').absolute()
        parent=(lab,1,10)
        nested=lab/'pg'/'base'
        def identity(path):
            return (path,1,10 if path==lab else 11 if path==nested.parent else 12)
        with patch.object(RUNNER.OWN,'path_identity',side_effect=identity),patch.object(Path,'is_dir',return_value=True):
            self.assertEqual(RUNNER.contained_directory(nested,parent),(nested,1,12))
            with self.assertRaises(RuntimeError):
                RUNNER.contained_directory(nested,(lab,1,99))
            with self.assertRaises(RuntimeError):
                RUNNER.contained_directory(lab.parent/'unowned',parent)
        def redirected(path):
            return (lab.parent/'unowned',1,99) if path==nested.parent else identity(path)
        with patch.object(RUNNER.OWN,'path_identity',side_effect=redirected),patch.object(Path,'is_dir',return_value=True):
            with self.assertRaises(RuntimeError):
                RUNNER.contained_directory(nested,parent)

    def test_reusable_database_name_cannot_replace_saved_identity(self):
        obj=object.__new__(RUNNER.Case)
        db=Mock(created=True,name='synthetic')
        obj.own_db=db
        obj.require_case_identity=Mock()
        obj.db_identity=(Path('F:/synthetic'),1,42)
        obj.db_parent_identity=(Path('F:/synthetic-parent'),1,17)
        obj.backend='postgres'
        obj.db_catalog_identity='7000'
        obj.bind_pg=Mock(return_value='1663')
        obj.pg_catalog_identity=Mock(return_value='8000')
        with self.assertRaisesRegex(RuntimeError,'OID or physical directory identity changed'):
            obj.custody('candidate-cleanup',db,cleanup=True)
        obj.backend='mssql'
        obj.db_catalog_identity=(42,'2026-12-05T17:03:59.123')
        obj.ms_catalog_identity=Mock(return_value=(42,'2026-12-05T17:04:00.123'))
        with patch.object(RUNNER,'contained_directory',return_value=obj.db_identity):
            with self.assertRaisesRegex(RuntimeError,'database id or creation time changed'):
                obj.custody('candidate-cleanup',db,cleanup=True)

    def test_serialized_schema_matches_exact_field_edit_and_only_measured_move(self):
        def table(name,fields):
            return '{"'+name+'","N",1,"",{'+str(len(fields))+''.join(','+field for field in fields)+'},{0},{0},1,"R",{0},{0},"",0,0}'
        field='{"Fld70",0,{1,{"R",0,0,"Reference20",3}},"",0}'
        old=[table('Chrc40',[]),table('Reference20',[]),table('ConfigChngR',[])]
        new=[table('Reference20',[]),table('Chrc40',[field]),table('ConfigChngR',[])]
        def snapshot(entries,status=100,dropped=None,other=()):
            data=('\ufeff{0,{'+str(len(entries))+','+','.join(entries)+'}}').encode()
            row=lambda v:RUNNER.row_bytes(v,'postgres')
            settled={'schemaid':0,'status':status,'currentschema':row(data),
                     'newgencreated':row(RUNNER.EMPTY_GENERATION),'newgendropped':row(dropped or RUNNER.EMPTY_GENERATION)}
            return {'tables':{'dbschema':[{'serializeddata':row(data)}],
                              'schemastorage':[settled,*other]}}
        before,after=snapshot(old),snapshot(new)
        RUNNER.stored_schema_delta(before,after,'_chrc40','_reference20',70,True)
        retired=[table('Reference20',[]),table('Chrc40',[]),table('ConfigChngR',[])]
        RUNNER.stored_schema_delta(after,snapshot(retired),'_chrc40','_reference20',70,False)
        negatives=[snapshot(new,200),snapshot(new,dropped=b'not settled'),
                   snapshot(new,other=[{'schemaid':1}]),
                   snapshot([table('Chrc40',[field]),table('Reference20',[]),table('ConfigChngR',[])]),
                   snapshot([table('Reference20',[field]),table('Chrc40',[field]),table('ConfigChngR',[])]),
                   snapshot([table('Reference20',[]),table('Chrc40',[field.replace('Reference20','Reference21')]),table('ConfigChngR',[])])]
        mismatched=deepcopy(after)
        mismatched['tables']['schemastorage'][0]['currentschema']=before['tables']['dbschema'][0]['serializeddata']
        negatives.append(mismatched)
        for mutated in negatives:
            with self.assertRaises(RuntimeError):
                RUNNER.stored_schema_delta(before,mutated,'_chrc40','_reference20',70,True)

    def test_synthetic_relations_are_linked_and_not_system_rows(self):
        rows=RUNNER.seed_records(relations())
        self.assertEqual(len(rows),10)
        self.assertTrue(all(len(values)==2 for values in rows.values()))
        self.assertEqual(rows['Catalog'][0]['_idrref'],bytes([9])*16)
        for i in range(2):
            self.assertEqual(
                rows['BusinessProcess'][i]['_headtaskrref'],rows['Task'][i]['_idrref'])
            self.assertEqual(
                rows['Task'][i]['_pointrref'],rows['RoutePoints'][i]['_idrref'])
            self.assertEqual(
                rows['LeadingCK'][i]['_ckinds55_idrref'], rows['ChartOfCalculationTypes'][i]['_idrref'])
            self.assertEqual(rows['LeadingCK'][i]['_leadingckleadingck_rtref'], bytes.fromhex('00000037'))

    def test_seed_renderer_requires_exact_column_census_and_disposable_db(self):
        table=relations()['Task']
        records=RUNNER.seed_records(relations())['Task']
        for backend,db,key in [
            ('mssql','ibcmd_rs_autonomy_817_01234567','column'),
            ('postgres','ibcmd817_registry_01234567','column_name'),
        ]:
            columns=[{'table':table,key:name,'type':'timestamp' if name=='_version' else 'other'}
                     for name in records[0]]
            snapshot={'tables':{table:[]},'catalog':{'columns':columns}}
            sql=RUNNER.seed_statement(snapshot,table,records,backend,db)
            self.assertTrue(sql.startswith('INSERT INTO '))
            self.assertEqual('_version' in sql,backend=='postgres')
            self.assertNotIn('DELETE',sql)
            with self.assertRaisesRegex(RuntimeError,'unbound synthetic seed database'):
                RUNNER.seed_statement(snapshot,table,records,backend,'real_customer_db')
            wrong=dict(snapshot,catalog={'columns':columns[:-1]})
            with self.assertRaisesRegex(RuntimeError,'unexpected seed column census'):
                RUNNER.seed_statement(wrong,table,records,backend,db)
            populated=dict(snapshot,tables={table:[records[0]]})
            with self.assertRaisesRegex(RuntimeError,'not empty'):
                RUNNER.seed_statement(populated,table,records,backend,db)

    def test_retirement_changes_only_last_member_of_selected_owner(self):
        task=RUNNER.OWNERS[4]
        path=RUNNER.path_for(task)
        prior={path:('<owner><Attribute uuid="'+str(RUNNER.ANCHOR[1])+'"/></owner>').encode(),
               'Configuration.xml':b'root'}
        added=dict(prior)
        attr=RUNNER.ATTRIBUTES[4]
        added[path]+=str(attr[1]).encode()
        added['Other.xml']=b'retained independent edit'
        retired=RUNNER.without_field(added,task,attr,prior)
        self.assertEqual(retired[path],prior[path])
        self.assertEqual(retired['Other.xml'],added['Other.xml'])
        self.assertEqual(RUNNER.cdi_key(task,attr),'Task.CovTask.Attribute.OwnerReference')
        with self.assertRaisesRegex(RuntimeError,'retired identity not in source'):
            RUNNER.without_field(prior,task,attr,prior)

    def test_row_comparison_ignores_version_only_when_explicit(self):
        left=[{'_version':1,'_idrref':'one','_name':'before'}]
        right=[{'_version':2,'_idrref':'one','_name':'before'}]
        self.assertNotEqual(RUNNER.stable_rows(left),RUNNER.stable_rows(right))
        self.assertEqual(RUNNER.stable_rows(left,omit_version=True),
                         RUNNER.stable_rows(right,omit_version=True))
        right[0]['_name']='different'
        self.assertNotEqual(RUNNER.stable_rows(left,omit_version=True),
                            RUNNER.stable_rows(right,omit_version=True))

    def test_entire_xdto_projection_refuses_wrong_namespace_order_duplicate_and_unrelated_change(self):
        owner,attr=RUNNER.OWNERS[4],RUNNER.ATTRIBUTES[4]
        before=(b'<model xmlns="http://v8.1c.ru/8.1/xdto"><objectType name="TaskObject.CovTask">\r\n'
                b'\t\t\t<property name="Executed" type="xs:boolean"/>\r\n</objectType>'
                b'<objectType name="Other"><property name="Preserved" type="xs:string"/></objectType></model>')
        line=(f'\t\t\t<property xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="{attr[0]}" '
              f'type="d4p1:{RUNNER.TARGET}"/>\r\n').encode()
        after=before.replace(b'</objectType>',line+b'</objectType>',1)
        RUNNER.xdto_delta(before,after,owner,attr,[],True)
        RUNNER.xdto_delta(after,before,owner,attr,[(attr[0],str(attr[1]),[])],False)
        for bad in (after.replace(RUNNER.CURRENT_CONFIG.encode(),b'urn:wrong'),
                    after.replace(b'Preserved',b'Replaced'),
                    after.replace(line,line+line),
                    before.replace(b'\t\t\t<property name="Executed"',line+b'\t\t\t<property name="Executed"',1)):
            with self.assertRaises(RuntimeError):
                RUNNER.xdto_delta(before,bad,owner,attr,[],True)

    def test_complete_registry_projection_binds_member_class_and_preserves_other_rows(self):
        owner,attr=RUNNER.OWNERS[4],RUNNER.ATTRIBUTES[4]
        root_id,owner_id,sibling=(str(uuid.UUID(int=n)) for n in (1,2,3))
        nil=str(uuid.UUID(int=0))
        source={'Configuration.xml':f'<MetaDataObject><Configuration uuid="{root_id}"></Configuration></MetaDataObject>'.encode(),
                RUNNER.path_for(owner):f'<MetaDataObject><Task uuid="{owner_id}"><ChildObjects/></Task></MetaDataObject>'.encode()}
        inserted=f'<Attribute uuid="{attr[1]}"><Properties><Name>{attr[0]}</Name><Synonym/></Properties></Attribute>'
        target=dict(source)
        target[RUNNER.path_for(owner)]=target[RUNNER.path_for(owner)].replace(
            b'<ChildObjects/>',f'<ChildObjects>{inserted}</ChildObjects>'.encode())
        root_class='cf4abeab-37b2-11d4-940f-008048da11f9'
        sibling_class='cf4abea6-37b2-11d4-940f-008048da11f9'
        owner_class=RUNNER.OWNER_CLASSES[owner[0]]
        attr_class=RUNNER.ATTRIBUTE_CLASSES[owner[0]]
        def row(identity,parent,kind,name):
            return f'{identity},{parent},{kind},"{name}",{{1,0}},0,0'
        root=row(root_id,nil,0,'Configuration')
        task=row(owner_id,root_id,1,owner[2])
        old=(f'{{4,{{3,{root_class},{owner_class},{sibling_class}}},'
             f'{{3,{root},{task},{row(sibling,root_id,2,"Catalog")}}}}}').encode()
        new=(f'{{4,{{4,{root_class},{owner_class},{attr_class},{sibling_class}}},'
             f'{{4,{root},{task},{row(attr[1],owner_id,2,attr[0])},{row(sibling,root_id,3,"Catalog")}}}}}').encode()
        RUNNER.registry_delta(old,new,owner,attr,source,target,True)
        RUNNER.registry_delta(new,old,owner,attr,target,source,False)
        for bad in (new.replace(attr_class.encode(),RUNNER.ATTRIBUTE_CLASSES['ChartOfAccounts'].encode()),
                    new.replace(b'"Catalog"',b'"OtherCatalog"'),
                    new.replace(sibling.encode(),owner_id.encode())):
            with self.assertRaises(RuntimeError):
                RUNNER.registry_delta(old,bad,owner,attr,source,target,True)

    def test_cdi_full_identity_and_stored_unrelated_generation(self):
        owner,attr=RUNNER.OWNERS[4],RUNNER.ATTRIBUTES[4]
        owner_name='Task.CovTask'
        unrelated='Catalog.CovTemplate'
        owner_id,other_id=(str(uuid.UUID(int=n)) for n in (4,5))
        old,new,stable=(uuid.UUID(int=n) for n in (31,32,33))
        generation=lambda value:value.bytes_le.hex()+'00000000'
        identity={owner_name:(owner_id,None,True),unrelated:(other_id,None,True)}
        previous=(identity,{owner_name:generation(old),unrelated:generation(stable)})
        child=RUNNER.cdi_key(owner,attr)
        after=(dict(identity,**{child:(str(attr[1]),owner_name,False)}),
               {owner_name:generation(new),unrelated:generation(stable),child:None})
        wire=f'{{1,3,"",{uuid.UUID(int=9)},"{owner_id}",{new},"{other_id}",{stable}}}'.encode()
        encoder=zlib.compressobj(wbits=-15)
        packed=encoder.compress(wire)+encoder.flush()
        snapshot={'tables':{'config':[{'filename':'versions','partno':0,'datasize':len(packed),
                    'binarydata':{'binary':base64.b64encode(packed).decode()}}]}}
        RUNNER.cdi_delta(previous,after,owner,attr,True,snapshot)
        for component,key,value in ((0,child,(str(attr[1]),unrelated,False)),
                                    (0,child,(str(attr[1]),owner_name,True)),
                                    (1,unrelated,generation(new)),(1,owner_name,generation(old))):
            mutated=deepcopy(after)
            mutated[component][key]=value
            with self.assertRaises(RuntimeError):
                RUNNER.cdi_delta(previous,mutated,owner,attr,True,snapshot)

    def test_population_maps_distinct_real_references_and_refuses_any_other_cell_change(self):
        table='_task57'; catalog='_reference60'; number=61
        column=RUNNER.field_column(number)
        values=lambda n:RUNNER.row_bytes(bytes([n])*16,'postgres')
        before={'catalog':{'columns':[]},'tables':{
            'config':[],'configsave':[],'params':[],'files':[],
            table:[{'_idrref':values(i),'_version':0,column:values(0),'_name':str(i)} for i in (1,2)],
            catalog:[{'_idrref':values(i)} for i in (9,10)]}}
        mapping=RUNNER.bound_fill_values(before,table,catalog,number,'postgres')
        after=deepcopy(before)
        for row in after['tables'][table]:
            row[column]=mapping[RUNNER.SQL.canonical(row['_idrref'])]
        RUNNER.verify_fill_delta(before,after,table,number,mapping,'postgres')
        for where,key,value in ((table,'_name','changed'),(table,column,values(0)),(catalog,'_idrref',values(11))):
            mutated=deepcopy(after)
            mutated['tables'][where][0][key]=value
            with self.assertRaises(RuntimeError):
                RUNNER.verify_fill_delta(before,mutated,table,number,mapping,'postgres')

    def test_postgres_field_definition_has_no_default_domain_identity_or_generation(self):
        column={'data_type':'bytea','udt_name':'bytea','udt_schema':'pg_catalog','is_nullable':'NO',
                'column_default':None,'domain_schema':None,'domain_name':None,'is_identity':'NO',
                'is_generated':'NEVER','generation_expression':None,'ordinal_position':11}
        RUNNER.verify_reference_column(column,'postgres',11)
        for key,value in (('column_default','arbitrary'),('domain_name','unexpected'),
                          ('is_identity','YES'),('is_generated','ALWAYS'),('ordinal_position',10),
                          ('is_nullable','YES'),('udt_schema','public')):
            with self.assertRaises(RuntimeError):
                RUNNER.verify_reference_column(dict(column,**{key:value}),'postgres',11)

    def test_absence_requires_filenotfound_not_permission_failure(self):
        path=Mock()
        path.lstat.side_effect=FileNotFoundError
        self.assertTrue(RUNNER.absent(path))
        path.lstat.side_effect=PermissionError
        with self.assertRaises(PermissionError):
            RUNNER.absent(path)
        path.lstat.side_effect=None
        self.assertFalse(RUNNER.absent(path))

    def test_service_promotion_rejects_unrelated_cache_and_descriptor_changes(self):
        owner=RUNNER.OWNERS[4]
        owner_id=str(uuid.UUID(int=8))
        source={RUNNER.path_for(owner):f'<Task uuid="{owner_id}">'.encode()}
        def stored(name,data):
            return {'filename':name,'partno':0,'datasize':len(data),'attributes':0,
                    'binarydata':{'binary':base64.b64encode(data).decode()}}
        def epoch(offset):
            entries=','.join(f'"{name}",{uuid.UUID(int=offset+i)}' for i,name in enumerate(RUNNER.CACHE_ORDER))
            return f'{{0,16,{entries}}}'.encode()
        old_params=[stored(RUNNER.NAMES_TABLES,b'complete bytes'),
                    stored('dbnames',b'prior'),stored('dbnamesversion-dbnames',f'{{0,{uuid.UUID(int=71)}}}'.encode()),
                    stored('siversions',epoch(100)),stored(RUNNER.SQL.REGISTRY,b'old registry'),stored(RUNNER.PG.XDTO,b'old XDTO')]
        new_params=[stored(RUNNER.NAMES_TABLES,b'complete bytes'),
                    stored('dbnames',b'new'),stored('dbnamesversion-dbnames',f'{{0,{uuid.UUID(int=72)}}}'.encode()),
                    stored('siversions',epoch(200)),stored(RUNNER.SQL.REGISTRY,b'new registry'),stored(RUNNER.PG.XDTO,b'new XDTO')]
        before={'catalog':{},'tables':{'config':[stored(owner_id,b'old descriptor'),stored('versions',b'old versions')],
                                       'configsave':[],'params':old_params,'files':[]}}
        staged=deepcopy(before)
        staged['tables']['configsave']=[stored(owner_id,b'new descriptor'),stored('versions',b'new versions'),stored('deleted',b'0')]
        after=deepcopy(before)
        after['tables']['config']=staged['tables']['configsave'][:2]
        after['tables']['params']=new_params
        RUNNER.service_delta(before,staged,after,owner,source)
        for table,name in [('params',RUNNER.NAMES_TABLES),('params','unrelated'),('files','unrelated'),('config','unrelated')]:
            mutated=deepcopy(after)
            mutated['tables'][table]=[row for row in mutated['tables'][table] if row['filename']!=name]+[stored(name,b'corruption')]
            with self.assertRaises(RuntimeError):
                RUNNER.service_delta(before,staged,mutated,owner,source)

    def test_epoch_census_rejects_wrong_service_identity_and_order_with_compact_diagnostics(self):
        canonical='cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si'
        typo='cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8f.si'
        self.assertIn(canonical,RUNNER.CACHE_ORDER)
        def wire(names):
            entries=','.join(f'"{name}",{uuid.UUID(int=100+i)}' for i,name in enumerate(names))
            return f'{{0,16,{entries}}}'.encode()
        self.assertEqual(len(RUNNER.epoch_map(wire(RUNNER.CACHE_ORDER))),16)
        facts={}
        with self.assertRaises(RuntimeError):
            RUNNER.epoch_map(wire([typo if name==canonical else name for name in RUNNER.CACHE_ORDER]),facts)
        self.assertEqual(facts['missing'],[canonical])
        self.assertEqual(facts['unexpected'],[typo])
        with self.assertRaises(RuntimeError):
            RUNNER.epoch_map(wire(tuple(reversed(RUNNER.CACHE_ORDER))))

    def test_epoch_fixture_is_bound_to_all_sixteen_typed_schema_constants(self):
        RUNNER.verify_cache_schema()
        for name in RUNNER.CACHE_ORDER:
            self.assertEqual(str(uuid.UUID(name[:-3])),name[:-3])

    def test_recovery_artifact_location_is_backend_specific(self):
        case=object.__new__(RUNNER.Case)
        with tempfile.TemporaryDirectory() as folder:
            case.run=Path(folder)
            for backend,location in [('postgres','candidate-data/config-apply-recovery'),('mssql','tmp/ibcmd-rs/config-apply-recovery')]:
                case.backend=backend
                root,artifacts=case.artifact_paths()
                self.assertEqual(root,case.run/location)
                self.assertEqual(artifacts,set())


if __name__=='__main__':
    unittest.main()
