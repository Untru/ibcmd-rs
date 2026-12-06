"""Offline regression for the pinned compact main fixture runner (#817)."""
import copy
import importlib.util
import os
import pathlib
import re
import sys
import unittest
from types import SimpleNamespace
from unittest import mock

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location('fixture_runner', pathlib.Path(__file__).with_name('own-task7-fixture-mssql.py'))
RUN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RUN)
FIXTURES = pathlib.Path(os.environ.get('IBCMD_TASK7_TEST_FIXTURES', str(RUN.REPO/'tests/fixtures/1c-fixtures')))


class FixtureTests(unittest.TestCase):
    def test_only_archived_cross_family_configuration_order_is_admitted(self):
        for profile in RUN.PROFILES:
            with self.subTest(profile=profile):
                witness=RUN.fixture_witness(FIXTURES,profile)
                group_order=witness['archive']['order']
                self.assertEqual(group_order,('Language','Constant','Catalog','Enum','InformationRegister'))
                source=witness['base']['files']; canonical=dict(source)
                config=source['Configuration.xml']
                match=re.search(rb'(<ChildObjects>\r?\n)(.*?)(\t\t</ChildObjects>)',config,re.S)
                lines=match[2].splitlines(keepends=True)
                by_kind=lambda line: re.search(rb'<([A-Za-z]+)>',line)[1].decode()
                sorted_lines=sorted(lines,key=lambda line:group_order.index(by_kind(line)))
                canonical['Configuration.xml']=config[:match.start(2)]+b''.join(sorted_lines)+config[match.end(2):]
                self.assertTrue(RUN.compare_source(source,canonical,group_order)['configuration_child_grouping'])
                catalogs=[i for i,line in enumerate(sorted_lines) if by_kind(line)=='Catalog']
                changed=list(sorted_lines); changed[catalogs[0]],changed[catalogs[1]]=changed[catalogs[1]],changed[catalogs[0]]
                for invalid in (changed,sorted_lines[1:], [line.replace(b'<Constant>',b'<Catalog>').replace(b'</Constant>',b'</Catalog>') for line in sorted_lines]):
                    bad=dict(canonical); bad['Configuration.xml']=config[:match.start(2)]+b''.join(invalid)+config[match.end(2):]
                    with self.assertRaises(RuntimeError): RUN.compare_source(source,bad,group_order)
                bad=dict(canonical); bad['Configuration.xml']=canonical['Configuration.xml'].replace(b'<Vendor/>',b'<Vendor>Wrong</Vendor>')
                with self.assertRaises(RuntimeError): RUN.compare_source(source,bad,group_order)

    def test_unvalidated_output_never_becomes_a_deletion_identity(self):
        case=SimpleNamespace(run=pathlib.Path('owned-case'),case_identity=('case',1,2),
                            witness={'base':{'files':{}},'archive':{'order':()}},receipt={},export=mock.Mock(),
                            clean_output=mock.Mock(),check_new_stage_paths=mock.Mock(),record=mock.Mock())
        observed=('output',3,4)
        with mock.patch.object(RUN.PHYS,'absent',return_value=True), \
             mock.patch.object(pathlib.Path,'iterdir',return_value=iter(())), \
             mock.patch.object(RUN.OWN,'path_identity',return_value=observed), \
             mock.patch.object(RUN.PG,'read_output',return_value=({'ConfigDumpInfo.xml':b'bad'},observed)), \
             mock.patch.object(RUN,'compare_source',side_effect=RuntimeError('unvalidated source')):
            with self.assertRaisesRegex(RuntimeError,'unvalidated source'):
                RUN.Case.compare_export(case,'export',{})
        self.assertIsNone(case.clean_output.call_args.args[2])

    def test_refusal_with_extra_error_or_stdout_never_passes(self):
        proc=SimpleNamespace(returncode=1,stdout=b'',stderr=b'expected\r\n')
        case=SimpleNamespace(config=mock.Mock(return_value=proc),own_db=object(),capture=mock.Mock(),receipt={},record=mock.Mock())
        with mock.patch.object(RUN.UPDATE,'exact_snapshot'):
            RUN.Case.unchanged_command(case,'refusal',{},'config',exit_code=1,diagnostic='expected\n')
            for stdout,stderr in ((b'wrong output\n',b'expected\r\n'),(b'',b'expected\r\nextra\r\n'),(b'',b'expected')):
                proc.stdout,proc.stderr=stdout,stderr
                with self.assertRaises(RuntimeError):
                    RUN.Case.unchanged_command(case,'refusal',{},'config',exit_code=1,diagnostic='expected\n')

    def test_both_exact_pinned_base_sources_have_complete_identities(self):
        for profile in RUN.PROFILES:
            with self.subTest(profile=profile):
                witness = RUN.fixture_witness(FIXTURES, profile)
                self.assertEqual(len(witness['base']['files']), 8)
                self.assertEqual(len(witness['identities']), 9)
                self.assertEqual(witness['identities']['InformationRegister.CovAdoptedRegister.Dimension.CovDimension'][0], '5109b623-d840-529a-8c46-61f2d5df2c04')
                self.assertEqual(len(witness['extension']['files']), 55)
                self.assertEqual(witness['separator_names'], [])

    def test_readback_does_not_hide_missing_or_changed_source(self):
        witness = RUN.fixture_witness(FIXTURES, RUN.PROFILES[0])
        source = witness['base']['files']
        self.assertEqual(RUN.compare_source(source, source)['exact_bytes'], 8)
        removed = dict(source)
        removed.pop('Constants/CovAdoptedConstant.xml')
        with self.assertRaises(RuntimeError):
            RUN.compare_source(source, removed)
        changed = dict(source)
        path = 'Constants/CovAdoptedConstant.xml'
        changed[path] = changed[path].replace(b'<Name>CovAdoptedConstant</Name>', b'<Name>Changed</Name>')
        with self.assertRaises(RuntimeError):
            RUN.compare_source(source, changed)
        changed = dict(source)
        changed[path] = changed[path].replace(b'http://www.w3.org/2001/XMLSchema"', b'urn:other-schema"')
        self.assertNotEqual(changed[path], source[path])
        with self.assertRaises(RuntimeError):
            RUN.compare_source(source, changed)

    def test_cdi_identity_parent_and_version_presence_not_waived(self):
        witness = RUN.fixture_witness(FIXTURES, RUN.PROFILES[0])
        ids = witness['identities']
        stored = {identity: 'a'*40 for identity, parent in ids.values() if parent is None}
        cdi = ({name: (identity, parent, identity in stored) for name,(identity,parent) in ids.items()},
               {name: stored.get(identity) for name,(identity,_) in ids.items()})
        RUN.check_identity_versions(ids, cdi, stored)
        wrong = copy.deepcopy(cdi)
        name = 'InformationRegister.CovAdoptedRegister.Dimension.CovDimension'
        identity = wrong[0][name][0]
        wrong[0][name] = (identity, None, False)
        with self.assertRaises(RuntimeError):
            RUN.check_identity_versions(ids, wrong, stored)
        wrong = copy.deepcopy(cdi)
        name = 'Catalog.CovBase'
        identity, parent, _ = wrong[0][name]
        wrong[0][name] = (identity, parent, False)
        wrong[1][name] = None
        with self.assertRaises(RuntimeError):
            RUN.check_identity_versions(ids, wrong, stored)


if __name__ == '__main__':
    unittest.main()
