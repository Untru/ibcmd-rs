import json
import pathlib
import tempfile
import unittest
from unittest.mock import patch
import fixture_paths as f


class FixtureContract(unittest.TestCase):
    def test_actual_pinned_checkout(self):
        f.validate()

    def test_missing_checkout_is_an_error(self):
        with tempfile.TemporaryDirectory() as td:
            with self.assertRaisesRegex(ValueError, 'missing'):
                f.check_identity(pathlib.Path(td))

    def identity_case(self, stage, head='a' * 40):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            module = f.fixture_root(root)
            module.mkdir(parents=True)
            (module / '.git').write_text('gitdir: unused', encoding='utf-8')
            with patch.object(f, 'git', side_effect=[stage, head, f.URL, '']):
                f.check_identity(root)

    def test_non_gitlink_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'pinned'):
            self.identity_case('100644 ' + 'a' * 40 + ' 0\t' + f.SUBMODULE)

    def test_wrong_revision_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'HEAD differs'):
            self.identity_case('160000 ' + 'a' * 40 + ' 0\t' + f.SUBMODULE, 'b' * 40)

    def baseline_case(self, mutate):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            module = f.fixture_root(root)
            def put(path, data):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(data), encoding='utf-8')
            base = root/'tests/fixtures/coverage/build/set'
            native = module/'coverage/build/set'
            put(base/'baseline.json', {'equal': ['CovOne']})
            put(native/'manifest.json', {'variants': [{'name': 'CovOne', 'status': 'platform_proven'}]})
            put(module/'coverage-records/source-probes.json', {'cases': [{'id': 'one'}]})
            put(root/'tests/fixtures/coverage-records/source-probe-expectations.json', {'cases': {'one': {'expected_failure': 'precise'}}})
            mutate(base, native, put)
            return f.check_baselines(root, module)

    def test_existing_expectations_are_kept(self):
        self.assertEqual(self.baseline_case(lambda *_: None), (1, 1, 1))

    def test_identity_interface_can_require_native_parity(self):
        def change(base, native, put):
            root = base.parents[4]
            module = f.fixture_root(root)
            put(module/'coverage-records/source-probes.json', {'cases': [{'id': 'one', 'native_behavior': 'native_cf', 'operation': {'kind': 'identity'}, 'target': 'Interfaces/Probe.xml'}]})
            put(root/'tests/fixtures/coverage-records/source-probe-expectations.json', {'cases': {'one': {'expected_parity': 'native_interface_descriptor'}}})
        self.assertEqual(self.baseline_case(change), (1, 1, 1))

    def test_mutated_source_cannot_be_relabeled_as_native_parity(self):
        def change(base, native, put):
            root = base.parents[4]
            put(root/'tests/fixtures/coverage-records/source-probe-expectations.json', {'cases': {'one': {'expected_parity': 'native_interface_descriptor'}}})
        with self.assertRaisesRegex(ValueError, 'unsupported parity'):
            self.baseline_case(change)

    def test_ambiguous_refusal_and_parity_is_rejected(self):
        def change(base, native, put):
            root = base.parents[4]
            put(root/'tests/fixtures/coverage-records/source-probe-expectations.json', {'cases': {'one': {'expected_failure': 'precise', 'expected_parity': 'native_interface_descriptor'}}})
        with self.assertRaisesRegex(ValueError, 'exactly one'):
            self.baseline_case(change)

    def test_removed_set_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'orphaned baseline set'):
            self.baseline_case(lambda base, native, put: (native/'manifest.json').unlink())

    def test_removed_variant_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'orphaned baseline entries'):
            self.baseline_case(lambda base, native, put: put(native/'manifest.json', {'variants': []}))

    def test_removed_storage_path_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'orphaned baseline entries'):
            self.baseline_case(lambda base, native, put: put(base/'storage-baseline.json', {'equal': ['missing.xml']}))

    def test_missing_refusal_is_rejected(self):
        def change(base, native, put):
            root = base.parents[4]
            put(root/'tests/fixtures/coverage-records/source-probe-expectations.json', {'cases': {}})
        with self.assertRaisesRegex(ValueError, 'probe IDs'):
            self.baseline_case(change)


class MatrixContract(unittest.TestCase):
    def setUp(self):
        first, second = '8.3.27.2214/forms', '8.5.1.1529/forms'
        source = 'CommonForms/Probe.xml'
        self.native = [{'set': folder, 'source': source, 'scope': 'native_cf'}
                       for folder in (first, second)]
        self.variants = {folder: {'name': 'Probe', 'status': 'platform_proven',
                                  'files': [{'path': source}]} for folder in (first, second)}
        self.classes = [{'id': 'I001', 'occurrences': 2, 'coverage_status': 'same_failure_cf',
                         'coverage': self.native}]
        self.probes = []
        self.expected = {}
        # I088 and I095 share a descriptor but exercise different source mutations.
        for class_id, probe, status, behavior in (
            ('I088', 'normalized', 'same_failure_xml_normalized', 'accepted_then_normalized_away'),
            ('I095', 'refused', 'same_failure_legacy_xml', 'refused_by_current_native'),
        ):
            link = {'set': second, 'source': source, 'scope': behavior, 'probe': probe}
            self.classes.append({'id': class_id, 'occurrences': 1, 'coverage_status': status,
                                 'coverage': [link]})
            self.probes.append({'id': probe, 'set': second, 'failure_source': source,
                                'target': 'CommonForms/Probe/Ext/Form.xml', 'native_behavior': behavior})
            self.expected[probe] = {'expected_failure': 'precise'}
        self.matrix = {
            'schema_version': 1, 'failed_xml_rows': 4, 'classes': self.classes,
            'class_counts': {'same_failure_cf': 1, 'same_failure_xml_normalized': 1,
                             'same_failure_legacy_xml': 1},
        }

    def check(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            module = f.fixture_root(root)

            def put(path, data):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(data), encoding='utf-8')

            for folder, variant in self.variants.items():
                put(module/'coverage'/folder/'manifest.json', {'variants': [variant]})
            put(module/'coverage-records/source-probes.json', {'cases': self.probes})
            put(root/'tests/fixtures/coverage-records/source-probe-expectations.json',
                {'cases': self.expected})
            return f.check_matrix(root, module, self.matrix)

    def test_same_source_distinct_sets_and_probes(self):
        self.probes.append({'id': 'interface', 'set': '8.5.1.1529/interfaces',
                            'native_behavior': 'native_cf', 'operation': {'kind': 'identity'},
                            'failure_source': 'Interfaces/Probe.xml', 'target': 'Interfaces/Probe.xml'})
        self.expected['interface'] = {'expected_parity': 'native_interface_descriptor'}
        self.assertEqual(self.check(), (3, 2, 2))

    def test_file_must_be_proven_in_the_referenced_set(self):
        variant = self.variants[self.native[0]['set']]
        variant['status'] = 'platform_refused'
        with self.assertRaises(ValueError):
            self.check()

    def test_missing_native_file_is_rejected(self):
        self.native[0]['source'] = 'CommonForms/Missing.xml'
        with self.assertRaises(ValueError):
            self.check()

    def test_missing_probe_is_rejected(self):
        self.probes.pop()
        with self.assertRaises(ValueError):
            self.check()

    def test_unchanged_interface_is_both_native_and_an_identity_probe(self):
        # I027 keeps the original XML as its probe, without a refusal.
        link = self.native[0]
        target = 'Interfaces/Probe.xml'
        self.variants[link['set']]['files'] = [{'path': target}]
        link.update(source=target, probe='interface')
        self.probes.append({'id': 'interface', 'set': link['set'], 'target': target,
                            'failure_source': target, 'native_behavior': 'native_cf',
                            'operation': {'kind': 'identity'}})
        self.expected['interface'] = {'expected_parity': 'native_interface_descriptor'}
        self.assertEqual(self.check(), (3, 2, 3))
        self.expected['interface'] = {'expected_failure': 'unexpected'}
        with self.assertRaises(ValueError):
            self.check()

    def test_probe_requires_a_refusal_expectation(self):
        self.expected['normalized'] = {'expected_parity': 'native_interface_descriptor'}
        with self.assertRaises(ValueError):
            self.check()

    def test_probe_must_match_its_set_source_and_behavior(self):
        for key, wrong in [('set', self.native[0]['set']), ('failure_source', 'CommonForms/Other.xml'),
                           ('native_behavior', 'refused_by_current_native')]:
            with self.subTest(key=key), patch.dict(self.probes[0], {key: wrong}):
                with self.assertRaises(ValueError):
                    self.check()

    def test_swapped_probes_on_the_same_source_are_rejected(self):
        self.classes[1]['coverage'][0]['probe'] = 'refused'
        self.classes[2]['coverage'][0]['probe'] = 'normalized'
        with self.assertRaises(ValueError):
            self.check()

    def test_wrong_class_status_is_rejected_even_with_correct_counts(self):
        self.classes[1]['coverage_status'] = 'same_failure_legacy_xml'
        self.classes[2]['coverage_status'] = 'same_failure_xml_normalized'
        with self.assertRaises(ValueError):
            self.check()

    def test_wrong_occurrence_sum_is_rejected(self):
        self.classes[0]['occurrences'] += 1
        with self.assertRaises(ValueError):
            self.check()

    def test_wrong_class_counts_are_rejected(self):
        self.matrix['class_counts']['same_failure_cf'] += 1
        with self.assertRaises(ValueError):
            self.check()

    def test_duplicate_class_id_is_rejected(self):
        self.classes[1]['id'] = self.classes[0]['id']
        with self.assertRaises(ValueError):
            self.check()

    def test_valid_paths_cannot_be_reassigned_to_another_diagnostic(self):
        classes = [
            {'id': key, 'signature': key, 'coverage': [link]}
            for key, link in zip(('first', 'second'), self.native)
        ]
        matches = [
            {'class': case['id'], 'diagnostic': case['signature'], 'scope': 'native_cf',
             'reproductions': [{'set': link['set'], 'source': link['source']}]}
            for case, link in zip(classes, self.native)
        ]
        f.check_reproductions(classes, matches)
        classes[0]['coverage'], classes[1]['coverage'] = classes[1]['coverage'], classes[0]['coverage']
        with self.assertRaises(ValueError):
            f.check_reproductions(classes, matches)


if __name__ == '__main__':
    unittest.main()
