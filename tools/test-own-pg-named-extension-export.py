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

    def test_refusal_exact_not_any_failure(self):
        good=SimpleNamespace(returncode=0xffffffff,stderr=(RUN.MISSING_CAS+'\r\n').encode())
        self.assertEqual(RUN.refusal(good,RUN.MISSING_CAS),RUN.MISSING_CAS)
        for code,message in ((0,RUN.MISSING_CAS),(1,RUN.MISSING_CAS),(0xffffffff,'unrelated failure'),
                             (0xffffffff,RUN.MISSING_CAS+'\nextra')):
            with self.assertRaises(RuntimeError): RUN.refusal(SimpleNamespace(returncode=code,stderr=message.encode()),RUN.MISSING_CAS)
        self.assertEqual(RUN.refusal(SimpleNamespace(returncode=1,stderr=RUN.ABSENT_NAME.encode()),RUN.ABSENT_NAME),RUN.ABSENT_NAME)

    def test_cleanup_block_before_inventory_is_accounted(self):
        case=object.__new__(RUN.Case); case.receipt={}
        case.clean_owned=Mock(side_effect=PermissionError('blocked'))
        case.record=Mock()
        path=Path('owned-output')
        with self.assertRaises(PermissionError): case.clean_output('cycle',path)
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['status'],'blocked')
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['path'],str(path))
        case.clean_owned.assert_called_once_with('cycle',path,source=True)
        self.assertFalse(case.receipt['success'])

    def test_cleanup_success_needs_verified_absence(self):
        case=object.__new__(RUN.Case); case.receipt={}; case.record=Mock(); case.clean_owned=Mock()
        with patch.object(RUN.PHYS,'absent',return_value=False):
            with self.assertRaises(RuntimeError): case.clean_output('cycle',Path('output'))
        self.assertEqual(case.receipt['cycle_cleanup']['cycle']['status'],'blocked')

    def test_stage_name_is_exact_generated_v4_only(self):
        self.assertTrue(RUN.is_owned_stage('.ibcmd-rs-extension-export-01234567-0123-4123-8123-0123456789ab'))
        for name in ('.ibcmd-rs-extension-export-01234567-0123-5123-8123-0123456789ab',
                     '.ibcmd-rs-extension-export-user', 'prefix.ibcmd-rs-extension-export-01234567-0123-4123-8123-0123456789ab',
                     '.ibcmd-rs-extension-backup-01234567-0123-4123-8123-0123456789ab'):
            self.assertFalse(RUN.is_owned_stage(name))


if __name__=='__main__': unittest.main()
