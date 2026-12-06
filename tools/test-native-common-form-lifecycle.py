"""Offline checks of the frozen/own File comparison; no platform invocation."""
import copy
import importlib.util
from pathlib import Path
import unittest
import zlib


SPEC = importlib.util.spec_from_file_location('common_forms', Path(__file__).with_name('native-common-form-lifecycle.py'))
ORACLE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ORACLE)
OWNER = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'


def row(name, data=b''):
    return {'name': name, 'part': 0, 'size': len(data), 'attributes': 0, 'hex': data.hex()}


def packed(data):
    encoder = zlib.compressobj(wbits=-15)
    return encoder.compress(data) + encoder.flush()


def fixture():
    services = {
        'CONFIG': [row(OWNER), row(OWNER + '.0'), row('unrelated')],
        'CONFIGSAVE': [], 'FILES': [],
        'PARAMS': [row('DBNames', packed(b'{0,{0}}')), row('DBNamesVersion-DBNames', b'generation')],
    }
    tables = [
        {'name': name, 'definition': f'Table {{ name: "{name}", fields: [], indexes: [], records_page: 3, blob_page: 0, index_page: 4 }}',
         'field_names': [], 'data': {'rows': [None for _ in rows]}, 'keys': {'verified': len(rows)}}
        for name, rows in services.items()
    ]
    tables.append({'name': 'Application', 'definition': 'Table { name: "Application", fields: [], indexes: [], records_page: 6, blob_page: 0, index_page: 7 }',
                   'field_names': [], 'data': {'rows': [[1]]}, 'keys': {'verified': 1}})
    return {'services': services, 'tables': tables}


class CommonFormCensus(unittest.TestCase):
    def test_expected_owner_removal_is_not_schema_loss(self):
        before = fixture()
        after = copy.deepcopy(before)
        after['services']['CONFIG'] = [row('unrelated')]
        after['tables'][0]['data']['rows'] = [None]
        after['tables'][0]['keys']['verified'] = 1
        delta, ok = ORACLE.bound_own_physical_delta(before, after, {OWNER})
        self.assertTrue(ok)
        self.assertFalse(delta['table_definitions_equal'])  # original strict comparison
        self.assertTrue(delta['table_schema_equal'])
        self.assertEqual(delta['expected_removed_config_keys'], [(OWNER, 0), (OWNER + '.0', 0)])
        after['services']['CONFIG'] = [row('other')]
        self.assertFalse(ORACLE.bound_own_physical_delta(before, after, {OWNER})[1])
        after['tables'][0]['keys']['verified'] = 0
        with self.assertRaises(AssertionError):
            ORACLE.bound_own_physical_delta(before, after, {OWNER})

    def test_initial_logical_schema_only_normalizes_page_addresses(self):
        before = fixture()
        after = copy.deepcopy(before)
        app = after['tables'][-1]
        app['definition'] = app['definition'].replace('records_page: 6', 'records_page: 66')
        after['services']['PARAMS'][1] = row('DBNamesVersion-DBNames', b'new generation')
        delta = ORACLE.logical_initial_physical_delta(before, after)
        self.assertTrue(delta['schema_equal'])
        self.assertTrue(delta['dbnames_logical_equal'])
        self.assertEqual(delta['nonservice_data_or_key_changes'], [])
        app['data']['rows'][0][0] = 2
        self.assertEqual(ORACLE.logical_initial_physical_delta(before, after)['nonservice_data_or_key_changes'], ['Application'])
        app['definition'] = app['definition'].replace('indexes: []', 'indexes: [different]')
        self.assertFalse(ORACLE.logical_initial_physical_delta(before, after)['schema_equal'])
        app['definition'] += ' unknown'
        with self.assertRaises(AssertionError):
            ORACLE.logical_initial_physical_delta(before, after)


if __name__ == '__main__':
    unittest.main()
