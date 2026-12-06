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


def register_source():
    root,owner=str(uuid.UUID(int=1)),str(uuid.UUID(int=2))
    def member(kind,spec):
        name,identity=spec
        typed=('<Type><Type>xs:string</Type><StringQualifiers><Length>10</Length>'
               '<AllowedLength>Variable</AllowedLength></StringQualifiers></Type><Master>false</Master>'
               if kind=='Dimension' else '<Type><Type>cfg:CatalogRef.CovTemplate</Type></Type>')
        return f'\n\t\t\t<{kind} uuid="{identity}"><Properties><Name>{name}</Name><Synonym/>{typed}<Indexing>DontIndex</Indexing></Properties></{kind}>'
    xml=(f'<MetaDataObject><InformationRegister uuid="{owner}"><Properties>'
         '<InformationRegisterPeriodicity>Nonperiodical</InformationRegisterPeriodicity><WriteMode>Independent</WriteMode>'
         '<EnableTotalsSliceFirst>false</EnableTotalsSliceFirst><EnableTotalsSliceLast>false</EnableTotalsSliceLast>'
         '<DataHistory>DontUse</DataHistory></Properties><ChildObjects>'+
         ''.join(member(kind,spec) for kind,spec in [('Resource',RUNNER.REGISTER_RESOURCE),
                                                   ('Attribute',RUNNER.REGISTER_ANCHOR),
                                                   ('Dimension',RUNNER.REGISTER_DIMENSION)])+
         '\n\t\t</ChildObjects></InformationRegister></MetaDataObject>').encode()
    return {'Configuration.xml':f'<MetaDataObject><Configuration uuid="{root}"></Configuration></MetaDataObject>'.encode(),
            RUNNER.path_for(RUNNER.REGISTER):xml}


class RegisterControls(unittest.TestCase):
    def test_preregistered_disposable_targets_have_distinct_fixed_names(self):
        run_id=uuid.UUID('00000000-0000-4000-8000-000000000001')
        profiles=['8.3.27.2214','8.5.1.1529']
        backends=['mssql','postgres']
        root,targets=RUNNER.planned_targets(run_id,profiles,backends)
        self.assertEqual(root,RUNNER.LAB/'own-retained-physical-sql-00000000000040008000000000000001')
        self.assertEqual([target['database'] for target in targets.values()],
                         ['ibcmd_rs_autonomy_817_4d415244','ibcmd817_registry_115c8d27',
                          'ibcmd_rs_autonomy_817_649fb36c','ibcmd817_registry_24ab632f'])
        for target in targets.values():
            self.assertEqual(Path(target['directory']),RUNNER.LAB/'sql'/target['id'])
        self.assertEqual(RUNNER.planned_targets(run_id,list(reversed(profiles)),backends)[1],targets)
        with self.assertRaisesRegex(RuntimeError,'UUIDv4'):
            RUNNER.planned_targets(uuid.UUID(int=1),profiles,backends)
        with self.assertRaisesRegex(RuntimeError,'duplicate proposed case identity'):
            RUNNER.planned_targets(run_id,profiles*2,backends)

    def test_register_member_order_and_canonical_addition_anchor(self):
        source=register_source()
        members=RUNNER.require_register_source(source)
        self.assertEqual([kind for kind,*_ in members],['Resource','Attribute','Dimension'])
        donor=(f'<Attribute uuid="{RUNNER.DONOR_ID}">\n<Properties><Name>UnitOfMeasure</Name><Synonym/>'
               '<Type><Type>cfg:CatalogRef.CovBindingUnits</Type></Type>\n<Use>ForItem</Use>\n'
               '<Indexing>DontIndex</Indexing></Properties></Attribute>').encode()
        with patch.object(Path,'read_bytes',return_value=donor):
            target=RUNNER.add_field(Path('fixture'),'8.3.27.2214',source,RUNNER.REGISTER,RUNNER.REGISTER_ADDITION)
        self.assertEqual([name for _,name,*_ in RUNNER.owner_members(target,RUNNER.REGISTER)],
                         [RUNNER.REGISTER_RESOURCE[0],RUNNER.REGISTER_ANCHOR[0],RUNNER.REGISTER_ADDITION[0],RUNNER.REGISTER_DIMENSION[0]])
        self.assertEqual(RUNNER.without_field(target,RUNNER.REGISTER,RUNNER.REGISTER_ADDITION,source),source)
        for old,new in ((b'<WriteMode>Independent</WriteMode>',b'<WriteMode>RecorderSubordinate</WriteMode>'),
                        (b'<Length>10</Length>',b'<Length>11</Length>'),(b'<Master>false</Master>',b'<Master>true</Master>')):
            bad=dict(source)
            path=RUNNER.path_for(RUNNER.REGISTER)
            bad[path]=bad[path].replace(old,new)
            with self.assertRaises(RuntimeError):
                RUNNER.require_register_source(bad)

    def test_register_seed_pairs_exact_dimension_resource_anchor_without_rowversion(self):
        numbers={'dimension':40,'resource':41,'anchor':42}
        table='_inforg39'
        records=RUNNER.register_seed_records(numbers)[RUNNER.REGISTER[0]]
        for backend in ('mssql','postgres'):
            rows=[{key:RUNNER.row_bytes(value,backend) if isinstance(value,bytes) else value for key,value in record.items()} for record in records]
            snapshot={'tables':{table:rows}}
            RUNNER.require_register_seed(snapshot,table,numbers,backend)
            for column,value in (('_fld40','Key2'),('_fld41rref',rows[1]['_fld41rref']),('_fld42rref',rows[1]['_fld42rref']),('_version',0)):
                bad=deepcopy(snapshot)
                bad['tables'][table][0][column]=value
                with self.assertRaises(RuntimeError):
                    RUNNER.require_register_seed(bad,table,numbers,backend)
        with self.assertRaises(RuntimeError):
            RUNNER.register_seed_records({'dimension':40,'resource':40,'anchor':42})

    def test_register_exact_logical_and_physical_dimension_index(self):
        numbers={'dimension':40,'resource':41,'anchor':42}
        table='_inforg39'
        expected='{"InfoRg39","N",39,"",{3,{"Fld40",0,{1,{"S",2147483658,0,"",0}},"",0},{"Fld41",0,{1,{"R",0,0,"Reference37",3}},"",0},{"Fld42",0,{1,{"R",0,0,"Reference37",3}},"",0}},{0},{1,{"ByDims",1,{1,"Fld40"},1,0,0,{0},0,0}},1,"S",{0},{0},"",0,0}'
        self.assertEqual(RUNNER.register_schema_entry(39,numbers,'Reference37'),RUNNER.HELPER.brace_tree(expected.encode()))
        def schema(entry):
            other='{"Reference37","N",37,"",{0},{0},{0},1,"R",{0},{0},"",0,0}'
            data=('\ufeff{0,{2,'+other+','+entry+'}}').encode()
            row=RUNNER.row_bytes(data,'mssql')
            return {'tables':{'DBSchema':[{'SerializedData':row}], 'SchemaStorage':[{
                'SchemaID':0,'Status':100,'CurrentSchema':row,
                'NewGenCreated':RUNNER.row_bytes(RUNNER.EMPTY_GENERATION,'mssql'),
                'NewGenDropped':RUNNER.row_bytes(RUNNER.EMPTY_GENERATION,'mssql')}]}}
        RUNNER.require_register_schema(schema(expected),table,'_Reference37',numbers)
        for altered in (expected.replace('"Fld40"},1,0,0','"Fld41"},1,0,0'),expected.replace('2147483658','2147483659')):
            with self.assertRaises(RuntimeError):
                RUNNER.require_register_schema(schema(altered),table,'_Reference37',numbers)
        ms={'name':table+'_1','column':'_Fld40','unique':True,'kind':'CLUSTERED','primary':False,
            'included':False,'descending':False,'key_ordinal':1}
        pg={'indexname':table+'_1','indexdef':f'CREATE UNIQUE INDEX {table}_1 ON public.{table} USING btree (_fld40)'}
        RUNNER.require_register_index([ms],table,'_fld40','mssql')
        RUNNER.require_register_index([pg],table,'_fld40','postgres')
        for altered in ({**ms,'column':'_Fld41'},{**ms,'unique':False},{**ms,'primary':True}):
            with self.assertRaises(RuntimeError):
                RUNNER.require_register_index([altered],table,'_fld40','mssql')
        facts={'name':pg['indexname'],'definition':pg['indexdef'],'unique':True,'clustered':True,'primary':False,'valid':True}
        RUNNER.require_pg_register_index([facts],table,'_fld40')
        for altered in ({**facts,'clustered':False},{**facts,'valid':False},{**facts,'primary':True}):
            with self.assertRaises(RuntimeError):
                RUNNER.require_pg_register_index([altered],table,'_fld40')

    def test_register_dimension_string_uses_exact_backend_type(self):
        numbers={'dimension':40,'resource':41,'anchor':42}
        ms=[{'column':'_Fld40','type':'nvarchar','max_length':20,'nullable':False},
            *[{'column':name,'type':'binary','max_length':16,'nullable':False,'precision':0,'scale':0}
              for name in ('_Fld41RRef','_Fld42RRef')]]
        RUNNER.require_register_columns(ms,numbers,'mssql')
        with self.assertRaises(RuntimeError):
            RUNNER.require_register_columns([{**ms[0],'max_length':22},*ms[1:]],numbers,'mssql')
        pg=[{'column_name':name,'data_type':kind,'udt_name':udt,'udt_schema':schema,
             'ordinal_position':at,'is_nullable':'NO','column_default':None,'domain_name':None,
             'domain_schema':None,'is_identity':'NO','is_generated':'NEVER','generation_expression':None}
            for at,(name,kind,udt,schema) in enumerate([
                ('_fld40','USER-DEFINED','mvarchar','public'),('_fld41rref','bytea','bytea','pg_catalog'),
                ('_fld42rref','bytea','bytea','pg_catalog')],1)]
        RUNNER.require_register_columns(pg,numbers,'postgres')
        with self.assertRaises(RuntimeError):
            RUNNER.require_register_columns([{**pg[0],'udt_name':'varchar'},*pg[1:]],numbers,'postgres')
        facts={'name':'_fld40','type':'mvarchar(10)','not_null':True}
        RUNNER.require_pg_register_dimension([facts],'_fld40')
        for wrong in ({**facts,'type':'mvarchar(11)'},{**facts,'not_null':False}):
            with self.assertRaises(RuntimeError):
                RUNNER.require_pg_register_dimension([wrong],'_fld40')

    def test_register_deleted_protocol_requires_exact_inline_flag_and_identity(self):
        attr=RUNNER.REGISTER_ADDITION
        def snapshot(text):
            encoder=zlib.compressobj(wbits=-15)
            data=encoder.compress(text.encode('utf-8-sig'))+encoder.flush()
            return {'tables':{'ConfigSave':[{'FileName':'deleted','PartNo':0,'DataSize':len(data),'BinaryData':RUNNER.row_bytes(data,'postgres')}]}}
        RUNNER.require_register_deleted({'tables':{'ConfigSave':[]}},attr,True)
        RUNNER.require_register_deleted(snapshot(f'1,"{attr[1]}",1'),attr,False)
        for wire in ('0',f'1,"{attr[1]}",0',f'2,"{attr[1]}",1,"other",0'):
            with self.assertRaises(RuntimeError):
                RUNNER.require_register_deleted(snapshot(wire),attr,False)

    def test_register_record_set_key_and_ordered_registry_are_bound(self):
        source=register_source()
        root,owner=str(uuid.UUID(int=1)),str(uuid.UUID(int=2))
        classes=['cf4abeab-37b2-11d4-940f-008048da11f9',RUNNER.OWNER_CLASSES[RUNNER.REGISTER[0]],
                 *[RUNNER.REGISTER_MEMBER_CLASSES[role] for role in ('Resource','Attribute','Dimension')]]
        def record(identity,parent,kind,name):
            return f'{identity},{parent},{kind},"{name}",{{1,0}},0,0'
        records=[record(root,str(uuid.UUID(int=0)),0,'Configuration'),record(owner,root,1,'CovTemplate'),
                 *[record(spec[1],owner,kind,spec[0]) for kind,spec in enumerate((RUNNER.REGISTER_RESOURCE,RUNNER.REGISTER_ANCHOR,RUNNER.REGISTER_DIMENSION),2)]]
        def registry(rows):
            return ('{4,{5,'+','.join(classes)+'},{'+str(len(rows))+','+','.join(rows)+'}}').encode()
        before_registry=registry(records)
        enterprise='http://v8.1c.ru/8.1/data/enterprise'
        xs='http://www.w3.org/2001/XMLSchema'
        before=(f'<model xmlns="http://v8.1c.ru/8.1/xdto" xmlns:xs="{xs}"><package>\r\n'
                '\t\t<objectType name="InformationRegisterRecord.CovTemplate">\r\n'
                '\t\t\t<property name="CovDimension" type="xs:string"/>\r\n'
                f'\t\t\t<property xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="{RUNNER.REGISTER_RESOURCE[0]}" type="d4p1:{RUNNER.TARGET}"/>\r\n'
                f'\t\t\t<property xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="{RUNNER.REGISTER_ANCHOR[0]}" type="d4p1:{RUNNER.TARGET}"/>\r\n'
                '\t\t</objectType>\r\n'
                '\t\t<objectType name="InformationRegisterRecordSet.CovTemplate">\r\n'
                f'\t\t\t<property xmlns:d4p1="{enterprise}" name="Filter" type="d4p1:Filter"/>\r\n'
                f'\t\t\t<property xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="Record" type="d4p1:InformationRegisterRecord.CovTemplate" lowerBound="0" upperBound="999999999"/>\r\n'
                '\t\t</objectType>\r\n\t\t<objectType name="InformationRegisterRecordKey.CovTemplate">\r\n'
                '\t\t\t<property name="CovDimension" type="xs:string" lowerBound="0"/>\r\n'
                '\t\t</objectType>\r\n</package></model>').encode()
        with patch.object(RUNNER.SQL,'registry_plain',return_value=before_registry),patch.object(RUNNER,'xdto_xml',return_value=before):
            RUNNER.require_register_caches({},source)
        # Attribute QName values do not get resolved by ElementTree itself.
        # The same textual prefix is legitimately rebound between Filter and
        # Record, so both incorrect declarations and missing bindings must fail.
        with patch.object(RUNNER.SQL,'registry_plain',return_value=before_registry):
            bad=[before.replace(b'lowerBound="0"/>',b'lowerBound="1"/>'),
                 before.replace(f'xmlns:xs="{xs}"'.encode(),b'xmlns:xs="urn:wrong"'),
                 before.replace(f' xmlns:xs="{xs}"'.encode(),b''),
                 before.replace(f'xmlns:d4p1="{enterprise}"'.encode(),b'xmlns:d4p1="urn:wrong"'),
                 before.replace(f' xmlns:d4p1="{enterprise}"'.encode(),b''),
                 before.replace(f'xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="Record"'.encode(),
                                f'xmlns:d4p1="{enterprise}" name="Record"'.encode()),
                 before.replace(f' xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="Record"'.encode(),b' name="Record"')]
            for name in (RUNNER.REGISTER_RESOURCE[0],RUNNER.REGISTER_ANCHOR[0]):
                attr=f'xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="{name}"'.encode()
                bad.extend([before.replace(attr,f'xmlns:d4p1="{enterprise}" name="{name}"'.encode()),
                            before.replace(b' '+attr,f' name="{name}"'.encode())])
            for xml in bad:
                with self.subTest(xml=xml),patch.object(RUNNER,'xdto_xml',return_value=xml),self.assertRaises(RuntimeError):
                    RUNNER.require_register_caches({},source)
        attr=RUNNER.REGISTER_ADDITION
        target=dict(source)
        path=RUNNER.path_for(RUNNER.REGISTER)
        target[path]=source[path].replace(b'\n\t\t\t<Dimension',f'\n\t\t\t<Attribute uuid="{attr[1]}"><Properties><Name>{attr[0]}</Name><Synonym/></Properties></Attribute>\n\t\t\t<Dimension'.encode())
        after_registry=registry(records[:4]+[record(attr[1],owner,3,attr[0])]+records[4:])
        RUNNER.registry_delta(before_registry,after_registry,RUNNER.REGISTER,attr,source,target,True)
        RUNNER.registry_delta(after_registry,before_registry,RUNNER.REGISTER,attr,target,source,False)
        with self.assertRaises(RuntimeError):
            RUNNER.registry_delta(before_registry,registry(records+[record(attr[1],owner,3,attr[0])]),RUNNER.REGISTER,attr,source,target,True)
        line=f'\t\t\t<property xmlns:d4p1="{RUNNER.CURRENT_CONFIG}" name="{attr[0]}" type="d4p1:{RUNNER.TARGET}"/>\r\n'.encode()
        after=before.replace(b'\t\t</objectType>',line+b'\t\t</objectType>',1)
        RUNNER.xdto_delta(before,after,RUNNER.REGISTER,attr,RUNNER.owner_attributes(source,RUNNER.REGISTER),True)
        with self.assertRaises(RuntimeError):
            RUNNER.xdto_delta(before,after.replace(b'lowerBound="0"/>',b'lowerBound="1"/>'),RUNNER.REGISTER,attr,RUNNER.owner_attributes(source,RUNNER.REGISTER),True)


class Controls(unittest.TestCase):
    def test_postgres_artifact_binds_current_database_and_namespace(self):
        identity=uuid.UUID('df555adb-c1ea-4535-8b40-c969496ff061')
        name='ibcmd_recovery_'+identity.hex
        db='ibcmd817_registry_12d7f401'
        lease={'generation':list(identity.bytes),'database':{'name':db,'oid':907765,
                  'address':'127.0.0.1/32','port':int(RUNNER.SQL.PG_PORT)},'owner':11,
               'source':[1]*32,'context':'measured'}
        manifest={'format':'ibcmd-postgres-retained-recovery-v3','populated':{'lease':lease}}
        post={'namespace':{'lease':deepcopy(lease),'metadata':{'name':name,'oid':907800,'owner':11,'closed':True},
                           'seal':{'postimage':[2]*32,'public_generation':[3]*32}}}
        facts=RUNNER.pg_artifact_binding(manifest,post,db,'907765')
        self.assertEqual(facts,{'name':name,'oid':907800,'owner':11})
        for changed in (('metadata','name','ibcmd_recovery_'+'0'*32),('metadata','oid',0),
                        ('metadata','owner',12),('metadata','closed',False),('lease','generation',[9]*16)):
            mutated=deepcopy(post)
            mutated['namespace'][changed[0]][changed[1]]=changed[2]
            with self.assertRaises(RuntimeError):
                RUNNER.pg_artifact_binding(manifest,mutated,db,'907765')
        with self.assertRaises(RuntimeError):
            RUNNER.pg_artifact_binding(manifest,post,db,'907766')
        with self.assertRaises(RuntimeError):
            RUNNER.pg_artifact_binding(manifest,{**post,'namespace':{**post['namespace'],'seal':None}},db,'907765')

    def test_postgres_namespace_and_artifact_change_refuse_cleanup(self):
        case=object.__new__(RUNNER.Case)
        case.backend='postgres'
        case.own_db=Mock()
        case.own_db.name='owned'
        case.custody=Mock()
        case.record=Mock()
        case.receipt={}
        facts={'name':'ibcmd_recovery_'+'1'*32,'oid':123,'owner':11}
        bound={'artifact':Path('only-current'), 'namespace':facts}
        case.pg=Mock(return_value=RUNNER.json.dumps([facts]))
        case.require_pg_namespace('present',bound,True)
        case.pg.return_value=RUNNER.json.dumps([{**facts,'oid':124}])
        with self.assertRaises(RuntimeError):
            case.require_pg_namespace('changed',bound,True)
        case.pg.return_value=RUNNER.json.dumps([facts])
        with self.assertRaises(RuntimeError):
            case.require_pg_namespace('still-present',bound,False)
        case.pg.return_value='[]'
        case.require_pg_namespace('absent',bound,False)
        case.inspect_pg_artifact=Mock(return_value={**bound,'content':'replaced'})
        case.clean_owned=Mock()
        with self.assertRaisesRegex(RuntimeError,'artifact changed'):
            case.clean_pg_artifact('cleanup',bound)
        case.clean_owned.assert_not_called()
        self.assertEqual(case.receipt['cycle_cleanup']['pg-artifact-custody-only-current']['status'],'blocked')

    def test_ambiguous_pg_artifact_census_blocks_containing_root_and_every_path(self):
        case=object.__new__(RUNNER.Case)
        case.backend='postgres'
        case.run=Path('synthetic-case').absolute()
        root=case.run/'candidate-data/config-apply-recovery'
        one,two=root/'first',root/'second'
        case.record=Mock()
        case.inspect_pg_artifact=Mock()
        for paths in (set(),{one,two}):
            case.receipt={}
            with self.assertRaises(RuntimeError):
                case.bind_pg_artifact('ambiguous',paths)
            blocked={Path(row['path']) for row in case.receipt['cycle_cleanup'].values() if row['status']=='blocked'}
            self.assertEqual(blocked,paths|{root})
        case.inspect_pg_artifact.assert_not_called()
        case.receipt={}
        with self.assertRaises(RuntimeError):
            case.require_pg_artifact_census(root,{one},{one,two})
        blocked={Path(row['path']) for row in case.receipt['cycle_cleanup'].values() if row['status']=='blocked'}
        self.assertEqual(blocked,{two,root})

    def test_pg_cleanup_rechecks_saved_exact_binding_after_process_guard(self):
        case=object.__new__(RUNNER.Case)
        case.backend='postgres'
        root=Path('synthetic-case').absolute()/'candidate-data/config-apply-recovery'
        target=root/'current'
        bound={'artifact':target,'parent_identity':(root,7,8),'identity':(target,7,9),
               'details':{'files':1,'bytes':14,'evidence_hashes':{'manifest.json':'expected'}}}
        case.record=Mock()
        case.call=Mock()
        case.receipt={}
        case.clean_owned=Mock()
        for changed in ({**bound,'identity':(target,7,99)},
                        {**bound,'parent_identity':(root,7,99)},
                        {**bound,'details':{**bound['details'],'evidence_hashes':{'manifest.json':'changed'}}}):
            case.receipt={}
            case.inspect_pg_artifact=Mock(side_effect=[bound,changed])
            with patch.object(RUNNER.shutil,'disk_usage',return_value=Mock(free=100)), \
                 patch.object(RUNNER.OWN,'remove_verified_scratch') as remove:
                with self.assertRaisesRegex(RuntimeError,'artifact changed'):
                    case.clean_pg_artifact('cleanup',bound)
                remove.assert_not_called()
            case.clean_owned.assert_not_called()
            self.assertEqual(case.receipt['cycle_cleanup']['pg-artifact-custody-current']['status'],'blocked')
        case.receipt={}
        case.inspect_pg_artifact=Mock(side_effect=[bound,bound])
        with patch.object(RUNNER.shutil,'disk_usage',return_value=Mock(free=100)), \
             patch.object(RUNNER.OWN,'remove_verified_scratch') as remove, \
             patch.object(RUNNER,'absent',return_value=True):
            case.clean_pg_artifact('cleanup',bound)
            remove.assert_called_once_with(target,bound['parent_identity'],bound['identity'])
        self.assertEqual(case.receipt['cycle_cleanup']['cleanup']['status'],'removed; verified absence')

    def test_replay_artifact_is_bound_before_refused_snapshot(self):
        case=object.__new__(RUNNER.Case)
        case.backend='postgres'
        case.args=Mock(recovery_scope='all')
        case.run=Path('synthetic-case').absolute()
        root=case.run/'candidate-data/config-apply-recovery'
        original,replay=root/'original',root/'replay'
        events=[]
        case.checked_pg_artifact_paths=Mock(side_effect=[(root,set()),(root,{original}),(root,set()),(root,{replay})])
        case.bind_pg_artifact=Mock(side_effect=lambda label,paths:events.append(('bind',label,paths)) or {'artifact':next(iter(paths))})
        case.primary=Mock()
        case.import_source=Mock()
        case.stage_change=Mock()
        case.clean_owned=Mock()
        case.structural_apply=Mock(side_effect=lambda label,*args:events.append(('apply',label)))
        case.verify_transition=Mock(return_value=17)
        case.verify_export=Mock(return_value='exact-source')
        case.apply=Mock()
        case.exact=Mock()
        case.verify_pg_artifact=Mock()
        case.require_pg_namespace=Mock()
        case.recover=Mock()
        case.clean_pg_artifact=Mock()
        def capture(label):
            events.append(('capture',label))
            if label=='test-replayed':
                raise RuntimeError('snapshot refused')
            return label
        case.capture=Mock(side_effect=capture)
        owner=RUNNER.OWNERS[0]
        with patch.object(RUNNER.REF,'write_tree'):
            with self.assertRaisesRegex(RuntimeError,'snapshot refused'):
                case.transition('test',{}, {},'prior',owner,RUNNER.ATTRIBUTES[0],{owner[0]:'_chrc40'},'before',True)
        self.assertEqual(events[-3:],[('apply','test-replay'),('bind','test-replay-artifact',{replay}),('capture','test-replayed')])

    def test_finalize_proves_current_public_snapshot_and_namespace_before_cleanup(self):
        case=object.__new__(RUNNER.Case)
        case.backend='postgres'
        case.args=Mock(binary=Path('ibcmd-rs.exe'))
        case.own_db=Mock()
        case.own_db.name='ibcmd817_registry_12d7f401'
        binding={'artifact':Path('current-replay'),'namespace':{'name':'ibcmd_recovery_'+'1'*32,'oid':123,'owner':11}}
        events=[]
        case.verify_pg_artifact=Mock(side_effect=lambda bound:events.append(('artifact',bound)))
        case.require_pg_namespace=Mock(side_effect=lambda label,bound,exists:events.append(('namespace',exists,bound)))
        case.custody=Mock(side_effect=lambda *args:events.append(('custody',args)))
        case.call=Mock(side_effect=lambda label,argv,**kwargs:events.append(('cli',argv,kwargs)))
        case.capture=Mock(side_effect=lambda label:events.append(('capture',label)) or 'after')
        case.exact=Mock(side_effect=lambda label,before,after:events.append(('exact',before,after)))
        case.clean_pg_artifact=Mock(side_effect=lambda label,bound:events.append(('cleanup',bound)))
        case.finalize_pg_generation('test',binding,'before')
        self.assertEqual([e[0] for e in events],['artifact','namespace','custody','cli','capture','exact','namespace','cleanup'])
        self.assertEqual(events[1][1],True)
        self.assertEqual(events[-2][1],False)
        self.assertEqual(events[3][1][1:3],['postgres-config-finalize',binding['artifact']])
        self.assertTrue(events[3][2]['own'])
        self.assertEqual(events[5][1:],('before','after'))
        case.call.side_effect=RuntimeError('finalize refused')
        case.clean_pg_artifact.reset_mock()
        with self.assertRaisesRegex(RuntimeError,'finalize refused'):
            case.finalize_pg_generation('refused',binding,'before')
        case.clean_pg_artifact.assert_not_called()
        case.call.side_effect=None
        case.exact.side_effect=RuntimeError('public snapshot changed')
        with self.assertRaisesRegex(RuntimeError,'public snapshot changed'):
            case.finalize_pg_generation('changed',binding,'before')
        case.clean_pg_artifact.assert_not_called()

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

    def test_route_point_negative_uses_bound_index_without_dropped_column_tombstone(self):
        table='_bprpoints59'
        ms={'table':table,'column':'_IDRRef','type':'binary','max_length':16,'nullable':False,'precision':0,'scale':0}
        pg={'table_name':table,'column_name':'_idrref','data_type':'bytea','udt_name':'bytea','udt_schema':'pg_catalog',
            'is_nullable':'NO','column_default':None,'domain_schema':None,'domain_name':None,
            'is_identity':'NO','is_generated':'NEVER','generation_expression':None,'ordinal_position':1}
        for backend,column,key in [('mssql',ms,'_IDRRef'),('postgres',pg,'_idrref')]:
            snapshot={'catalog':{'columns':[column]},'tables':{table:[{'_idrref':'one'},{'_idrref':'two'}]}}
            self.assertEqual(RUNNER.bound_route_point_drift_key(snapshot,table,backend),key)
            add,drop=RUNNER.drift_index_statements('owned_target','_bprpoints59_retained_witness_control',key,backend)
            self.assertTrue(add.startswith('CREATE INDEX '))
            self.assertTrue(drop.startswith('DROP INDEX '))
            self.assertNotIn('ALTER TABLE',add+drop)
            broken=deepcopy(snapshot)
            broken['catalog']['columns'][0].update({'max_length':15} if backend=='mssql' else {'ordinal_position':2})
            with self.assertRaises(RuntimeError):
                RUNNER.bound_route_point_drift_key(broken,table,backend)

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

    def test_cct_own_attribute_uses_measured_order_not_catalog_donor_order(self):
        for eol in (b'\n',b'\r\n'):
            prefix=b'\t\t<Use>ForItem</Use>'+eol
            suffix=b'\t\t<Indexing>DontIndex</Indexing>'+eol
            self.assertEqual(RUNNER.canonical_cct_attribute(prefix+suffix,eol),suffix+prefix)
            with self.assertRaises(RuntimeError):
                RUNNER.canonical_cct_attribute(prefix+b'<Other/>'+eol+suffix,eol)

    def test_source_mismatch_preserves_only_bounded_first_xml_diff(self):
        before={'owner.xml':b'<Use>ForItem</Use>\n<Indexing>DontIndex</Indexing>\n','same.xml':b'<Same/>'}
        after={'owner.xml':b'<Indexing>DontIndex</Indexing>\n<Use>ForItem</Use>\n','same.xml':b'<Same/>'}
        result=RUNNER.source_difference(before,after)
        self.assertEqual([r['path'] for r in result['changed']],['owner.xml'])
        self.assertEqual(result['first_xml_difference']['path'],'owner.xml')
        self.assertIn('<Indexing>DontIndex</Indexing>',result['first_xml_difference']['diff'])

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
