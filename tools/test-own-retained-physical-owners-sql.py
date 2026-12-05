"""In-memory checks for the own-only retained physical SQL matrix."""
import importlib.util
from pathlib import Path
import sys
import unittest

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


if __name__=='__main__':
    unittest.main()
