"""Offline comparison/census tests; this file never connects to a database."""
import copy
import base64
import hashlib
import importlib.util
from pathlib import Path
import sys
import unittest
import zlib

sys.dont_write_bytecode = True
spec=importlib.util.spec_from_file_location('sql_leaf_oracle',Path(__file__).with_name('native-retained-registry-sql.py'))
oracle=importlib.util.module_from_spec(spec)
spec.loader.exec_module(oracle)


def row(name, payload='AA=='):
    return {'FileName':name,'PartNo':0,'DataSize':1,'Attributes':0,'BinaryData':{'binary':payload},'Creation':{'datetime':'4026-12-04T01:02:03.0000000'},'Modified':{'datetime':'4026-12-04T01:02:03.0000000'}}


def snapshot():
    return {'tables':{'Config':[row('a'),row('b')],'ConfigSave':[],'Params':[row('registry')],'Files':[row('mobile')],'_Reference1':[{'ID':1,'Code':'seed'}]},'catalog':{'columns':[{'table':'_Reference1','column':'ID'}]}}


class CensusTests(unittest.TestCase):
    def test_order_independent_complete_rows_and_payloads(self):
        left=snapshot()
        right=copy.deepcopy(left)
        right['tables']['Config'].reverse()
        diff=oracle.differences(left,right)
        self.assertEqual(diff['tables_changed'],[])
        self.assertTrue(diff['catalog_equal'])
        self.assertFalse(any(diff['service_payload_changes'].values()))
        self.assertTrue(oracle.stage_empty(right))

    def test_unclassified_payload_and_application_differences_are_explicit(self):
        left=snapshot()
        right=copy.deepcopy(left)
        right['tables']['Params'][0]['BinaryData']={'binary':'AQ=='}
        right['tables']['Config'][0]['Modified']={'datetime':'4026-12-04T01:02:04.0000000'}
        right['tables']['_Reference1'][0]['Code']='changed'
        right['catalog']['columns'].append({'table':'_Reference1','column':'New'})
        diff=oracle.differences(left,right)
        self.assertEqual(diff['tables_changed'],['Config','Params','_Reference1'])
        self.assertEqual(diff['nonservice_tables_changed'],['_Reference1'])
        self.assertEqual(diff['service_payload_changes']['params'],[['registry',0]])
        self.assertEqual(diff['service_payload_changes']['config'],[])
        self.assertFalse(diff['catalog_equal'])

    def test_missing_duplicate_and_nonempty_stage_cannot_pass(self):
        source=snapshot()
        source['tables']['ConfigSave']=[row('pending')]
        self.assertFalse(oracle.stage_empty(source))
        duplicate=copy.deepcopy(source)
        duplicate['tables']['ConfigSave'].append(row('pending'))
        with self.assertRaises(RuntimeError): oracle.service_payloads(duplicate)
        del source['tables']['ConfigSave']
        with self.assertRaises(RuntimeError): oracle.stage_empty(source)
        with self.assertRaises(RuntimeError): oracle.service_payloads(source)

    def test_sql_and_pg_service_payload_representation_is_lossless(self):
        source=snapshot()
        pg=copy.deepcopy(source)
        for table in pg['tables'].values():
            for record in table:
                if 'BinaryData' in record:
                    record['BinaryData']='\\x00'
        self.assertEqual(oracle.service_payloads(source),oracle.service_payloads(pg))
        raw=[]
        for name,records in source['tables'].items():
            columns=list(records[0]) if records else ['FileName']
            raw.append({'name':name,'columns':[{'name':c} for c in columns],'rows':[[r[c] for c in columns] for r in records]})
        self.assertEqual(oracle.mssql_snapshot(raw,source['catalog']),source)

    def test_decimal_values_do_not_round_to_the_same_hash(self):
        first=oracle.read_json('{"value":12345678901234567890.1234567891}')
        second=oracle.read_json('{"value":12345678901234567890.1234567892}')
        self.assertNotEqual(oracle.canonical(first),oracle.canonical(second))

    def test_common_form_cache_comparison_reads_all_exact_streams(self):
        source = snapshot()
        source['tables']['Params'] = []
        expected = {}
        for kind, name in oracle.common_form.CACHES.items():
            plain = kind.encode()
            encoder = zlib.compressobj(wbits=-15)
            packed = encoder.compress(plain) + encoder.flush()
            source['tables']['Params'].append(row(name, base64.b64encode(packed).decode()))
            expected[kind] = hashlib.sha256(plain).hexdigest()
        self.assertEqual(oracle.common_form_caches(source), expected)
        source['tables']['Params'].pop()
        with self.assertRaises(RuntimeError): oracle.common_form_caches(source)

    def test_dbnames_census_requires_complete_identity_and_generation(self):
        source = snapshot()
        for name in oracle.common_form.NAME_ROWS:
            source['tables']['Params'].append(row(name))
        original = oracle.dbnames_payloads(source)
        self.assertEqual(len(original), 2)
        source['tables']['Params'][-1]['BinaryData'] = {'binary': 'AQ=='}
        self.assertNotEqual(oracle.dbnames_payloads(source), original)
        source['tables']['Params'].pop()
        with self.assertRaises(RuntimeError): oracle.dbnames_payloads(source)


if __name__=='__main__':
    unittest.main()
