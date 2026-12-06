"""Offline checks of the bounded frozen-graph export witness, never SQL."""
import copy
import importlib.util
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'runner', Path(__file__).with_name('own-pg-named-extension-export.py'))
RUN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RUN)


def sample():
    # Deliberately independent XML sample, not a call to the exporter or
    # output synthesized from the expectation parser.
    root = b'''<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"
      xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"
      xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">
      <Configuration uuid="11111111-1111-4111-8111-111111111111">
      <InternalInfo><xr:ContainedObject><xr:ClassId>33333333-3333-4333-8333-333333333333</xr:ClassId>
      <xr:ObjectId>44444444-4444-4444-8444-444444444444</xr:ObjectId></xr:ContainedObject></InternalInfo>
      <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Sample</Name><Synonym/><Comment/>
      <ConfigurationExtensionPurpose>Patch</ConfigurationExtensionPurpose><KeepMappingToExtendedConfigurationObjectsByIDs>true</KeepMappingToExtendedConfigurationObjectsByIDs>
      <NamePrefix/><ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode><ScriptVariant>Russian</ScriptVariant>
      <DefaultRoles><xr:Item xsi:type="xr:MDObjectRef">Role.SampleRole</xr:Item></DefaultRoles>
      <Vendor/><Version/><BriefInformation/><DetailedInformation/><Copyright/><VendorInformationAddress/><ConfigurationInformationAddress/>
      </Properties><ChildObjects><Role>SampleRole</Role></ChildObjects></Configuration></MetaDataObject>'''
    role = b'''<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Role uuid="22222222-2222-4222-8222-222222222222"><Properties><Name>SampleRole</Name><Synonym/><Comment/></Properties></Role></MetaDataObject>'''
    info = b'''<ConfigDumpInfo xmlns="http://v8.1c.ru/8.3/xcf/dumpinfo" version="2.20" format="Hierarchical"><ConfigVersions>
      <Metadata name="Configuration.Sample" id="11111111-1111-4111-8111-111111111111" configVersion="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"/>
      <Metadata name="Role.SampleRole" id="22222222-2222-4222-8222-222222222222" configVersion="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"/>
      </ConfigVersions></ConfigDumpInfo>'''
    expected = dict(version='2.20', name='Sample', role='SampleRole',
                    root_uuid='11111111-1111-4111-8111-111111111111',
                    role_uuid='22222222-2222-4222-8222-222222222222',
                    root_sha1='a'*40, role_sha1='b'*40, purpose='Patch',
                    compatibility='Version8_3_27', contained=[
                      ('33333333-3333-4333-8333-333333333333','44444444-4444-4444-8444-444444444444')])
    return expected, {'Configuration.xml':root, 'Roles/SampleRole.xml':role, 'ConfigDumpInfo.xml':info}


class WitnessTests(unittest.TestCase):
    def test_independent_frozen_two_profiles_three_purposes(self):
        all_uuids=set()
        for profile in RUN.UPDATE.PROFILES:
            w=RUN.UPDATE.read_oracle(profile)
            values=RUN.expectations(w['tables'],profile)
            self.assertEqual(tuple(values),RUN.UPDATE.NAMES)
            self.assertEqual([v['purpose'] for v in values.values()],['Patch','AddOn','Customization'])
            for name,v in values.items():
                self.assertEqual(v['name'],name)
                self.assertEqual(v['role'],'ОсновнаяРоль')
                self.assertEqual(len(v['contained']),7)
                self.assertIn(v['compatibility'],('Version8_3_27','Version8_5_1'))
                for identity in (v['root_uuid'],v['role_uuid']):
                    self.assertNotIn(identity,all_uuids)
                    all_uuids.add(identity)

    def test_bad_graph_refused(self):
        profile=RUN.UPDATE.PROFILES[0]
        data=RUN.UPDATE.read_oracle(profile)['tables']
        changed=copy.deepcopy(data); changed['configcas'].pop()
        with self.assertRaises(RuntimeError): RUN.expectations(changed,profile)

    def test_complete_independent_source(self):
        expectation,tree=sample()
        self.assertEqual(RUN.validate_source(tree,expectation)['file_count'],3)

    def test_missing_and_extra(self):
        expectation,tree=sample()
        for changed in ({k:v for k,v in tree.items() if k!='ConfigDumpInfo.xml'},
                        dict(tree,**{'Roles/SampleRole/Ext/Rights.xml':b'<Rights/>'})):
            with self.assertRaises(RuntimeError): RUN.validate_source(changed,expectation)

    def test_changed_properties_ids_and_cdi(self):
        expectation,tree=sample()
        for path,a,b in (
            ('Configuration.xml',b'>Patch<',b'>AddOn<'),
            ('Configuration.xml',b'Role.SampleRole',b'Role.ForeignRole'),
            ('Configuration.xml',b'<Role>SampleRole',b'<Role>ForeignRole'),
            ('Configuration.xml',b'44444444-4444-4444-8444-444444444444',b'55555555-5555-4555-8555-555555555555'),
            ('Configuration.xml',b'type="xr:MDObjectRef"',b'type="xr:Wrong"'),
            ('Roles/SampleRole.xml',b'22222222-2222-4222-8222-222222222222',b'55555555-5555-4555-8555-555555555555'),
            ('ConfigDumpInfo.xml',b'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',b'cccccccccccccccccccccccccccccccccccccccc'),
            ('ConfigDumpInfo.xml',b'format="Hierarchical"',b'format="Other"'),
            ('ConfigDumpInfo.xml',b'http://v8.1c.ru/8.3/xcf/dumpinfo',b'urn:fake'),
        ):
            changed=dict(tree); changed[path]=changed[path].replace(a,b)
            with self.subTest(path=path,old=a),self.assertRaises(RuntimeError): RUN.validate_source(changed,expectation)

    def test_bad_namespace_on_qname(self):
        expectation,tree=sample()
        changed=dict(tree)
        changed['Configuration.xml']=tree['Configuration.xml'].replace(
            b'type="xr:MDObjectRef"',b'type="bogus:MDObjectRef"')
        with self.assertRaises(RuntimeError): RUN.validate_source(changed,expectation)

    def test_wrong_scoped_qname_namespace(self):
        expectation,tree=sample()
        tree['Configuration.xml']=tree['Configuration.xml'].replace(
            b'<xr:Item xsi:type="xr:MDObjectRef"',b'<xr:Item xmlns:f="urn:wrong" xsi:type="f:MDObjectRef"')
        with self.assertRaises(RuntimeError): RUN.validate_source(tree,expectation)

    def test_xml_containers_and_empty_rows_reject_unclassified_content(self):
        expectation,tree=sample()
        mutations=(
            ('Configuration.xml',b'<InternalInfo>',b'<InternalInfo unknown="yes">'),
            ('Configuration.xml',b'<xr:ContainedObject>',b'<xr:ContainedObject>stray'),
            ('Configuration.xml',b'<xr:ClassId>',b'<xr:ClassId unknown="yes">'),
            ('Configuration.xml',b'</xr:ObjectId>',b'</xr:ObjectId>unexpected-tail'),
            ('Configuration.xml',b'<Properties>',b'<Properties>stray'),
            ('Configuration.xml',b'<DefaultRoles>',b'<DefaultRoles unknown="yes">'),
            ('Configuration.xml',b'<ChildObjects>',b'<ChildObjects>stray'),
            ('Configuration.xml',b'</MetaDataObject>',b'unknown-text</MetaDataObject>'),
            ('Roles/SampleRole.xml',b'<Properties>',b'<Properties unknown="yes">'),
            ('Roles/SampleRole.xml',b'</Properties>',b'</Properties>stray'),
            ('ConfigDumpInfo.xml',b'<ConfigVersions>',b'<ConfigVersions unknown="yes">'),
            ('ConfigDumpInfo.xml',b'<ConfigVersions>',b'<ConfigVersions>stray'),
            ('ConfigDumpInfo.xml',b'configVersion="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"/>',
             b'configVersion="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa">stray</Metadata>'),
            ('ConfigDumpInfo.xml',b'</ConfigVersions>',b'</ConfigVersions>stray'),
        )
        for path,before,after in mutations:
            changed=dict(tree); changed[path]=changed[path].replace(before,after)
            self.assertNotEqual(changed[path],tree[path])
            with self.subTest(path=path,before=before),self.assertRaises(RuntimeError):
                RUN.validate_source(changed,expectation)

    def test_xml_comments_and_processing_instructions_rejected_declaration_accepted(self):
        expectation,tree=sample()
        tree['Configuration.xml']=b'<?xml version="1.0" encoding="UTF-8"?>\n'+tree['Configuration.xml']
        self.assertEqual(RUN.validate_source(tree,expectation)['file_count'],3)
        for junk in (b'<!-- opaque -->',b'<?unknown instruction?>'):
            for changed in (tree['Configuration.xml'].replace(b'<Properties>',b'<Properties>'+junk),
                            tree['Configuration.xml']+junk):
                self.assertNotEqual(changed,tree['Configuration.xml'])
                with self.assertRaises(RuntimeError): RUN.validate_source(dict(tree,**{'Configuration.xml':changed}),expectation)
        utf16=tree['Configuration.xml'].decode('utf-8').replace('UTF-8','UTF-16').encode('utf-16-le')
        with self.assertRaises(RuntimeError): RUN.validate_source(dict(tree,**{'Configuration.xml':utf16}),expectation)

    def test_refusal_exact_not_any_failure(self):
        good=SimpleNamespace(returncode=0xffffffff,stderr=(RUN.MISSING_CAS+'\r\n').encode())
        self.assertEqual(RUN.refusal(good,RUN.MISSING_CAS),RUN.MISSING_CAS)
        for code,message in ((0,RUN.MISSING_CAS),(1,RUN.MISSING_CAS),(0xffffffff,'unrelated failure'),
                             (0xffffffff,RUN.MISSING_CAS+'\nextra')):
            with self.assertRaises(RuntimeError): RUN.refusal(SimpleNamespace(returncode=code,stderr=message.encode()),RUN.MISSING_CAS)
        self.assertEqual(RUN.refusal(SimpleNamespace(returncode=1,stderr=RUN.ABSENT_NAME.encode()),RUN.ABSENT_NAME),RUN.ABSENT_NAME)

    def test_cleanup_block_before_inventory_is_accounted(self):
        case=object.__new__(RUN.Case); case.receipt={}
        case.cleanup_root=Mock(side_effect=PermissionError('blocked'))
        case.record=Mock()
        path=Path('F:/owned/owned-output'); case.case_identity=(path.parent,1,1)
        with patch.object(RUN,'blocked_size',return_value={'bytes':17,'size_status':'measured'}),\
             patch.object(RUN.OWN,'remove_verified_scratch') as remove:
            with self.assertRaises(PermissionError): case.clean_output('cycle',path,(path,1,2))
        remove.assert_not_called()
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['status'],'blocked')
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['path'],str(path))
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['bytes'],17)
        self.assertFalse(case.receipt['success'])

    def test_cleanup_success_needs_verified_absence(self):
        case=object.__new__(RUN.Case); case.receipt={}; case.record=Mock(); case.cleanup_root=Mock(); case.call=Mock()
        path=Path('F:/owned/output'); identity=(path,1,2); case.case_identity=(path.parent,1,1)
        with patch.object(RUN.PHYS,'absent',return_value=False),patch.object(RUN.OWN,'path_identity',return_value=identity),\
             patch.object(RUN.OWN,'scratch_inventory',return_value=(identity,{'bytes':7,'evidence_hashes':{}})),\
             patch.object(RUN.OWN,'remove_verified_scratch') as remove:
            with self.assertRaises(RuntimeError): case.clean_output('cycle',path,identity)
        remove.assert_called_once_with(path,case.case_identity,identity)
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['status'],'blocked')

    def test_cleanup_unknown_or_changed_identity_does_not_adopt(self):
        path=Path('F:/owned/cycle-export'); identity=(path,1,2)
        for original,now in ((None,identity),(identity,(path,1,3))):
            case=object.__new__(RUN.Case); case.receipt={}; case.record=Mock()
            case.clean_owned=Mock(); case.cleanup_root=Mock(); case.case_identity=(path.parent,1,1)
            with patch.object(RUN.PHYS,'absent',return_value=False),patch.object(RUN.OWN,'path_identity',return_value=now),\
                 patch.object(RUN,'blocked_size',return_value={'bytes':17,'size_status':'measured'}),\
                 patch.object(RUN.OWN,'remove_verified_scratch') as remove:
                with self.assertRaises(RuntimeError): case.clean_output('cycle',path,original)
            remove.assert_not_called()
            self.assertEqual(case.receipt['cycle_cleanup']['cycle']['status'],'blocked')
            case.clean_owned.assert_not_called()

    def test_leftover_stage_never_readopted_even_valid_generated_name(self):
        path=Path('F:/owned'); name='.ibcmd-rs-extension-export-01234567-0123-4123-8123-0123456789ab'
        case=object.__new__(RUN.Case); case.receipt={}; case.record=Mock(); case.require_case_identity=Mock()
        case.run=Mock(); case.run.iterdir.return_value=[path/name]; case.clean_output=Mock(); case.block_output=Mock()
        with patch.object(RUN,'ordinary_file',return_value=False):
            with self.assertRaises(RuntimeError): case.check_new_stage_paths('cycle',set(),path/'cycle-export')
        case.clean_output.assert_not_called()
        self.assertEqual(case.block_output.call_args.args[1],path/name)

    def test_cleanup_inventory_cannot_replace_saved_identity(self):
        path=Path('F:/owned/output'); identity=(path,1,2)
        case=object.__new__(RUN.Case); case.receipt={}; case.record=Mock(); case.cleanup_root=Mock(); case.call=Mock()
        case.case_identity=(path.parent,1,1)
        with patch.object(RUN.PHYS,'absent',return_value=False),patch.object(RUN.OWN,'path_identity',return_value=identity),\
             patch.object(RUN.OWN,'scratch_inventory',return_value=((path,1,3),{'bytes':7,'evidence_hashes':{}})),\
             patch.object(RUN,'blocked_size',return_value={'bytes':7,'size_status':'measured'}),\
             patch.object(RUN.OWN,'remove_verified_scratch') as remove:
            with self.assertRaises(RuntimeError): case.clean_output('cycle',path,identity)
        remove.assert_not_called(); case.call.assert_not_called()
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['status'],'blocked')

    def test_known_output_cleanup_uses_original_identity_and_verifies_absence(self):
        path=Path('F:/owned/output'); identity=(path,1,2)
        case=object.__new__(RUN.Case); case.receipt={}; case.record=Mock(); case.cleanup_root=Mock(); case.call=Mock()
        case.case_identity=(path.parent,1,1)
        with patch.object(RUN.PHYS,'absent',side_effect=[False,True]),patch.object(RUN.OWN,'path_identity',return_value=identity),\
             patch.object(RUN.OWN,'scratch_inventory',return_value=(identity,{'bytes':7,'evidence_hashes':{}})),\
             patch.object(RUN.OWN,'remove_verified_scratch') as remove:
            case.clean_output('cycle',path,identity)
        remove.assert_called_once_with(path,case.case_identity,identity)
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['status'],'removed; verified absence')

    def test_unbound_size_never_traverses_link(self):
        parent=Path('F:/owned'); parent_id=(parent,1,2)
        target=Mock(); target.parent=parent
        target.lstat.return_value=SimpleNamespace(st_mode=RUN.stat.S_IFLNK,st_file_attributes=0,st_size=1024)
        with patch.object(RUN.OWN,'path_identity',return_value=parent_id):
            receipt=RUN.blocked_size(target,parent_id)
        self.assertIsNone(receipt['bytes'])
        self.assertIn('partial',receipt['size_status'])
        target.iterdir.assert_not_called()

    def test_final_prune_does_not_retry_blocked_path_or_parent(self):
        path=Path('F:/owned'); blocked=path/'cycle-export'; child=blocked/'foreign'; normal=path/'candidate-data'
        case=object.__new__(RUN.Case); case.receipt={'cycle_cleanup':{'blocked':{
            'path':str(child),'status':'blocked','bytes':19,'error':'unknown identity'}},'cleanup':{}}
        case.require_case_identity=Mock(); case.clean_owned=Mock(); case.record=Mock(); case.temp=path/'tmp'
        case.run=Mock(); case.run.iterdir.return_value=[blocked,normal]
        with patch.object(Path,'resolve',side_effect=AssertionError('must not resolve blocked target')):
            case.prune_scratch()
        self.assertEqual(case.clean_owned.call_count,1)
        self.assertEqual(case.clean_owned.call_args.args[1],normal)
        self.assertIn(str(child),case.receipt['cleanup']['scratch']['retained'])
        self.assertFalse(case.receipt['cleanup']['scratch']['complete'])


if __name__=='__main__': unittest.main()
