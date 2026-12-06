"""Offline validation of all-extension bundle evidence; no DB or disk scratch."""
import copy
import importlib.util
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True


def load(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(name + '.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SAMPLE = load('test-own-pg-named-extension-export')
RUN = load('own-pg-extension-bundle')


def two_children():
    expected, tree = SAMPLE.sample()
    other = copy.deepcopy(expected)
    other.update(name='Peer', root_uuid='55555555-5555-4555-8555-555555555555', root_sha1='c'*40)
    second = {path: data.replace(b'Configuration.Sample', b'Configuration.Peer')
              .replace(b'<Name>Sample</Name>', b'<Name>Peer</Name>')
              .replace(expected['root_uuid'].encode(), other['root_uuid'].encode())
              .replace(expected['root_sha1'].encode(), other['root_sha1'].encode())
              for path, data in tree.items()}
    return {'Sample': expected, 'Peer': other}, {'Sample': tree, 'Peer': second}


class BundleTests(unittest.TestCase):
    def test_helpers_are_the_reviewed_versions(self):
        self.assertEqual(RUN.helper_hashes(), RUN.HELPER_HASHES)

    def test_complete_independent_child_census(self):
        expected, tree = two_children()
        output = RUN.validate_bundle(tree, expected)
        self.assertEqual(output['file_count'], 6)
        self.assertEqual(set(output['children']), set(expected))
        self.assertFalse(output['native_xml_byte_parity_claimed'])
        self.assertEqual(RUN.validate_bundle({}, {})['child_count'],0)

    def test_missing_extra_case_and_cross_binding_refused(self):
        expected, tree = two_children()
        for changed in (
                {'Sample': tree['Sample']},
                dict(tree, Extra=tree['Sample']),
                {'sample': tree['Sample'], 'Peer': tree['Peer']},
                {'Sample': tree['Peer'], 'Peer': tree['Sample']}):
            with self.subTest(names=list(changed)), self.assertRaises(RuntimeError):
                RUN.validate_bundle(changed, expected)

    def test_invalid_later_child_refused(self):
        expected, tree = two_children()
        tree['Peer']['ConfigDumpInfo.xml'] = tree['Peer']['ConfigDumpInfo.xml'].replace(b'c'*40, b'e'*40)
        with self.assertRaises(RuntimeError):
            RUN.validate_bundle(tree, expected)

    def test_read_bundle_keeps_exact_root_and_child_identities(self):
        expected, trees = two_children()
        parent = Path('F:/owned-case')
        root = parent/'output'
        identities = {p:(p,1,i) for i,p in enumerate((parent,root,root/'Sample',root/'Peer'))}
        def tree_reader(path, root_identity, paths):
            self.assertEqual(root_identity, identities[root])
            self.assertEqual(paths, set(trees[path.name]))
            return trees[path.name], identities[path]
        with patch.object(RUN.OWN,'path_identity',side_effect=lambda p:identities[p]), \
                patch.object(Path,'is_dir',return_value=True), \
                patch.object(Path,'iterdir',return_value=[root/'Peer',root/'Sample']), \
                patch.object(RUN.NAMED,'read_output',side_effect=tree_reader):
            actual, identity = RUN.read_bundle(root,identities[parent],expected)
            self.assertEqual(actual,trees)
            self.assertEqual(identity,identities[root])
        with patch.object(RUN.OWN,'path_identity',side_effect=lambda p:identities[p]), \
                patch.object(Path,'is_dir',return_value=True), \
                patch.object(Path,'iterdir',return_value=[root/'Peer',root/'Unknown']), \
                patch.object(RUN.NAMED,'read_output') as reader:
            with self.assertRaises(RuntimeError): RUN.read_bundle(root,identities[parent],expected)
            reader.assert_not_called()
        def changed_identity(path, root_identity, paths):
            tree, identity = tree_reader(path,root_identity,paths)
            if path.name=='Peer': identity=(path,1,999)
            return tree,identity
        with patch.object(RUN.OWN,'path_identity',side_effect=lambda p:identities[p]), \
                patch.object(Path,'is_dir',return_value=True), \
                patch.object(Path,'iterdir',return_value=[root/'Peer',root/'Sample']), \
                patch.object(RUN.NAMED,'read_output',side_effect=changed_identity):
            with self.assertRaises(RuntimeError): RUN.read_bundle(root,identities[parent],expected)

    def test_exact_bundle_diagnostic(self):
        why = 'extension inventory: unclassified nonlocal extension in bundle'
        stderr = RUN.diagnostic(why).encode('utf8')
        for rc in (-1, 0xffffffff):
            self.assertEqual(RUN.refusal(SimpleNamespace(returncode=rc, stderr=stderr), why),
                             RUN.diagnostic(why))
        for rc, message in ((0, stderr), (2, stderr), (-1, stderr+b'\nextra')):
            with self.assertRaises(RuntimeError):
                RUN.refusal(SimpleNamespace(returncode=rc, stderr=message), why)

    def test_frozen_targets_bind_one_unshared_role(self):
        for profile in RUN.UPDATE.PROFILES:
            witness = RUN.UPDATE.read_oracle(profile)
            expected = RUN.NAMED.expectations(witness['tables'], profile)
            order = list(expected)
            name, digest, rows = RUN.corruption_target(witness['tables'], expected, order)
            self.assertEqual(name, order[-1])
            self.assertEqual(digest, expected[name]['role_sha1'])
            self.assertEqual(len(rows), 1)
            for invalid in (order[:-1], order[:-1]+order[:1], ['Absent',*order[1:]]):
                with self.assertRaises(RuntimeError):
                    RUN.corruption_target(witness['tables'], expected, invalid)
            shared = copy.deepcopy(expected)
            shared[order[0]]['root_sha1'] = digest
            with self.assertRaises(RuntimeError):
                RUN.corruption_target(witness['tables'], shared, order)

    def test_cross_backend_handoff_only_admits_all_local_graph_and_two_relations(self):
        for profile in RUN.UPDATE.PROFILES:
            witness = RUN.UPDATE.read_oracle(profile)
            current = {'tables':copy.deepcopy(witness['tables'])}
            with self.assertRaises(RuntimeError):
                RUN.cross_backend_projection(current,profile)
            # Pure expectation only; the live harness uses actual SQL postimage.
            rows=current['tables']['_extensionsinfo']
            for i,row in enumerate(rows):
                if row['_extname']==RUN.UPDATE.SELECTED:
                    rows[i]=RUN.UPDATE.project_row(row,'used-in-distributed-infobase',False)
            # No non-graph relation, auth table or extra service info is copied.
            tables,proof=RUN.cross_backend_projection(current,profile)
            self.assertEqual(set(tables),{'_extensionsinfo','configcas'})
            self.assertEqual(tables['_extensionsinfo'],rows)
            self.assertEqual(tables['configcas'],witness['tables']['configcas'])
            self.assertEqual(len(tables['configcas']),9)
            self.assertTrue(proof['all_hashes_and_graph_exact'])
            tables['_extensionsinfo'][0]['_extname']='Changed'
            self.assertNotEqual(tables['_extensionsinfo'],rows)


if __name__ == '__main__': unittest.main()
