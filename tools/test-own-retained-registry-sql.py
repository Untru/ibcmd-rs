"""Offline tests of the own-only registry plan and exact cache comparison."""
import base64
import hashlib
import importlib.util
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import zlib

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('own_registry', Path(__file__).with_name('own-retained-registry-sql.py'))
own = importlib.util.module_from_spec(spec)
spec.loader.exec_module(own)
role_spec = importlib.util.spec_from_file_location('own_role_display', Path(__file__).with_name('own-retained-role-display-file.py'))
role_display = importlib.util.module_from_spec(role_spec)
role_spec.loader.exec_module(role_display)
runtime_spec = importlib.util.spec_from_file_location('own_role_runtime', Path(__file__).with_name('own-role-runtime-permissions-file.py'))
role_runtime = importlib.util.module_from_spec(runtime_spec)
runtime_spec.loader.exec_module(role_runtime)
check_spec = importlib.util.spec_from_file_location('own_config_check', Path(__file__).with_name('own-config-check-sql.py'))
config_check = importlib.util.module_from_spec(check_spec)
check_spec.loader.exec_module(config_check)


def digest(value):
    return hashlib.sha256(value).hexdigest()


def packed(plain, level):
    encoder = zlib.compressobj(level=level, wbits=-15)
    return encoder.compress(plain) + encoder.flush()


def snapshot(stream):
    return {'tables': {'Config': [], 'ConfigSave': [], 'Files': [], 'Params': [{
        'FileName': own.SQL.REGISTRY, 'PartNo': 0, 'DataSize': len(stream), 'Attributes': 0,
        'BinaryData': {'binary': base64.b64encode(stream).decode()},
    }]}, 'catalog': {}}


def config_dump(entries, dialect='2.20'):
    return (f'<ConfigDumpInfo xmlns="http://v8.1c.ru/8.3/xcf/dumpinfo" format="Hierarchical" version="{dialect}"><ConfigVersions>'
            + entries + '</ConfigVersions></ConfigDumpInfo>').encode()


CONFIGURATION = '<Metadata name="Configuration.Probe" id="00000000-0000-0000-0000-000000000001" configVersion="' + 'a' * 40 + '"/>'
EVENT = '<Metadata name="EventSubscription.CovEvent_OnWrite" id="00000000-0000-0000-0000-000000000002" configVersion="' + 'b' * 40 + '"/>'


class RegistryPlanTests(unittest.TestCase):
    def test_check_negative_control_requires_exact_single_synthetic_row(self):
        descriptor = '00000000-0000-4000-8000-000000000003'
        row = {'FileName': descriptor, 'PartNo': 0, 'Data': 'fixture'}
        other = {'FileName': 'versions', 'PartNo': 0, 'Data': 'version'}
        before = {'tables': {'Config': [row, other], 'ConfigSave': [row], 'Application': [{'id': 1}]},
                  'catalog': {'definition': 'fixture'}}
        expected = config_check.remove_expected_descriptor(before, 'config', descriptor)
        self.assertEqual(expected['tables']['Config'], [other])
        self.assertEqual(expected['tables']['ConfigSave'], [row])
        self.assertEqual(expected['tables']['Application'], before['tables']['Application'])
        self.assertEqual(before['tables']['Config'], [row, other])
        before['tables']['Config'].append(dict(row, PartNo=1))
        with self.assertRaises(RuntimeError):
            config_check.remove_expected_descriptor(before, 'config', descriptor)

    def test_custody_consumers_pin_the_exact_reviewed_helper(self):
        tools = Path(__file__).parent
        expected = digest((tools / 'own-retained-registry-sql.py').read_bytes().replace(b'\r\n', b'\n'))
        for consumer, key in (
            ('own-generated-managed-form-sql.py', 'HELPER'),
            ('own-owned-form-pg-lifecycle.py', 'HELPER'),
            ('own-scheduled-job-sql.py', "'own-retained-registry-sql.py'"),
        ):
            with self.subTest(consumer=consumer):
                self.assertIn(f"{key}: '{expected}'", (tools / consumer).read_text(encoding='utf-8'))

    def test_retained_edit_uses_only_independently_bound_selected_path(self):
        for case, (relative, prior, next_value) in own.SQL.fixture.RETAINED_DESCRIPTORS.items():
            with self.subTest(case=case):
                old = b'<Properties>' + prior + b'</Properties>'
                original = {'Configuration.xml': digest(b'root'), relative: digest(old), 'Other.xml': digest(b'unchanged')}
                path, replacement, expected, changed = own.retained_edit(case, original, old, digest(old))
                self.assertEqual(path, relative)
                self.assertEqual(changed, [relative])
                self.assertEqual(replacement, b'<Properties>' + next_value + b'</Properties>')
                self.assertEqual(expected, {**original, relative: digest(replacement)})
                self.assertEqual(original[relative], digest(old))
                with self.assertRaises(RuntimeError):
                    own.retained_edit(case, original, old, digest(b'wrong frozen descriptor'))
                with self.assertRaises(RuntimeError):
                    own.retained_edit(case, {**original, relative: digest(b'drift')}, old, digest(old))
                for malformed in (b'<Properties/>', prior + prior):
                    with self.assertRaises(RuntimeError):
                        own.retained_edit(case, {**original, relative: digest(malformed)}, malformed, digest(malformed))

    def test_registry_control_sets_are_disjoint_from_roles_and_forms(self):
        self.assertEqual(own.MATRIX_CASES['registry'], own.RETAINED_CASES | own.MEMBERSHIP_CASES)
        self.assertEqual(len(own.RETAINED_CASES), 10)
        self.assertEqual(len(own.MEMBERSHIP_CASES), 2)
        self.assertFalse(own.REGISTRY_CASES & (own.ROLE_CASES | own.FORM_CASES))

    def test_retained_registry_requires_exact_packed_census(self):
        raw = b'unchanged registry' * 100
        original = snapshot(packed(raw, 0))
        recompressed = snapshot(packed(raw, 9))
        self.assertTrue(own.registry_cache_proof(original, original, original, False)['success'])
        self.assertFalse(own.registry_cache_proof(original, recompressed, original, False)['success'])
        self.assertFalse(own.registry_cache_proof(original, original, recompressed, False)['success'])

    def test_membership_requires_change_and_exact_inflated_inverse(self):
        raw = b'original registry' * 100
        original = snapshot(packed(raw, 0))
        changed = snapshot(packed(b'new membership', 9))
        restored = snapshot(packed(raw, 9))
        proof = own.registry_cache_proof(original, changed, restored, True)
        self.assertTrue(proof['success'])
        self.assertTrue(proof['reverse_registry_plain_exact'])
        self.assertFalse(proof['reverse_registry_packed_exact'])
        self.assertFalse(own.registry_cache_proof(original, original, restored, True)['success'])
        self.assertFalse(own.registry_cache_proof(original, changed, changed, True)['success'])

    def test_incomplete_or_trailing_registry_stream_is_not_evidence(self):
        stream = packed(b'complete registry', 9)
        original = snapshot(stream)
        for damaged in (stream[:-1], stream + b'\x00'):
            with self.assertRaises(RuntimeError):
                own.registry_cache_proof(original, snapshot(damaged), original, False)

    def test_dump_info_keeps_identity_and_generation_separate(self):
        profile = own.SQL.fixture.PROFILES[0]
        old, old_versions = own.dump_info(config_dump(CONFIGURATION + EVENT), profile)
        new, new_versions = own.dump_info(config_dump(CONFIGURATION + EVENT.replace('b' * 40, 'c' * 40)), profile)
        self.assertEqual(old, new)
        self.assertEqual(own.identity_digest(old), own.identity_digest(new))
        self.assertNotEqual(old_versions, new_versions)
        for data in (
            config_dump(CONFIGURATION + EVENT.replace('000000000002', '000000000001')),
            config_dump(CONFIGURATION + EVENT + EVENT),
            config_dump(CONFIGURATION + EVENT.replace('b' * 40, 'bad')),
            config_dump(CONFIGURATION + EVENT.replace('/>', ' unknown="x"/>')),
            config_dump(CONFIGURATION + EVENT, '2.21'),
            config_dump(CONFIGURATION.replace('/>', '>' + EVENT + '</Metadata>')),
        ):
            with self.assertRaises(RuntimeError):
                own.dump_info(data, profile)

    def test_dump_info_membership_projects_exact_controlled_identities(self):
        profile = own.SQL.fixture.PROFILES[0]
        old = config_dump(CONFIGURATION)
        donor = config_dump(CONFIGURATION + EVENT)
        relative = 'EventSubscriptions/CovEvent_OnWrite.xml'
        add = own.dump_info_plan(profile, 'root-leaf-registry-only-add', old, donor, ['Configuration.xml', relative], {relative: 'new-hash'})
        remove = own.dump_info_plan(profile, 'root-leaf-registry-only-remove', donor, donor, ['Configuration.xml', relative], {relative: None})
        self.assertEqual((add['before_identity_count'], add['after_identity_count']), (1, 2))
        self.assertEqual((remove['before_identity_count'], remove['after_identity_count']), (2, 1))
        self.assertEqual(add['after_identity_sha256'], remove['before_identity_sha256'])
        self.assertEqual(add['before_identity_sha256'], remove['after_identity_sha256'])
        with self.assertRaises(RuntimeError):
            own.dump_info_plan(profile, 'root-leaf-registry-only-add', old, old, ['Configuration.xml', relative], {relative: 'new-hash'})


class ScratchCleanupTests(unittest.TestCase):
    def test_remove_only_verified_owned_scratch_preserves_receipt(self):
        with tempfile.TemporaryDirectory(prefix='own-registry-cleanup-') as directory:
            root = Path(directory)
            case = root / 'case'
            case.mkdir()
            source = case / 'baseline-export'
            source.mkdir()
            (source / 'Configuration.xml').write_bytes(b'fixture')
            receipt = case / 'manifest.json'
            receipt.write_bytes(b'needed receipt')
            unrelated = root / 'user.xml'
            unrelated.write_bytes(b'not owned by case')
            parent_identity = own.path_identity(case)
            identity, details = own.scratch_inventory(source, parent_identity, source=True)
            self.assertEqual(details['evidence_hashes'], {'Configuration.xml': digest(b'fixture')})
            self.assertEqual(details['bytes'], 7)
            self.assertTrue(own.disposable_case_entry(source))
            self.assertFalse(own.disposable_case_entry(receipt))
            with self.assertRaises(RuntimeError):
                own.remove_verified_scratch(unrelated, parent_identity, own.path_identity(unrelated))
            own.remove_verified_scratch(source, parent_identity, identity)
            self.assertFalse(source.exists())
            self.assertEqual(receipt.read_bytes(), b'needed receipt')
            self.assertEqual(unrelated.read_bytes(), b'not owned by case')

    def test_scratch_link_is_not_followed_or_deleted(self):
        with tempfile.TemporaryDirectory(prefix='own-registry-link-') as directory:
            root = Path(directory)
            owner = root / 'case'
            owner.mkdir()
            outside = root / 'outside'
            outside.mkdir()
            (outside / 'user.xml').write_bytes(b'keep')
            target = owner / 'edited'
            target.mkdir()
            try:
                (target / 'link').symlink_to(outside, target_is_directory=True)
            except (OSError, NotImplementedError):
                self.skipTest('symbolic link creation unavailable')
            with self.assertRaises(RuntimeError):
                own.scratch_inventory(target, own.path_identity(owner), source=True)
            self.assertTrue(target.is_dir())
            self.assertEqual((outside / 'user.xml').read_bytes(), b'keep')

    def test_completed_case_keeps_only_minimum_needed_rights_evidence(self):
        with tempfile.TemporaryDirectory(prefix='own-registry-case-') as directory:
            lab = Path(directory)
            case = object.__new__(own.OwnCase)
            case.run = lab / 'case'
            case.run.mkdir()
            case.case_identity = own.path_identity(case.run)
            case.case, case.backend = 'rights-edit', 'postgres'
            case.own_db = SimpleNamespace(directory=lab / 'absent-sql')
            case.receipt = {'cleanup': {}, 'snapshots': {}, 'success': True}
            case.call = lambda *args, **kwargs: None  # no platform or SQL processes
            case.record = lambda: None
            for name in ('edited', 'applied-export', 'baseline-export', 'reversed-export'):
                tree = case.run / name
                (tree / own.RIGHTS_RELATIVE).parent.mkdir(parents=True)
                (tree / own.RIGHTS_RELATIVE).write_bytes(name.encode())
                (tree / 'Roles/CovObjectRights.xml').write_bytes(b'header')
                (tree / 'Configuration.xml').write_bytes(b'full tree')
            (case.run / 'tmp').mkdir()
            (case.run / 'tmp/work').write_bytes(b'cache')
            (case.run / 'manifest.json').write_bytes(b'kept manifest')
            with patch.object(own, 'LAB', lab):
                case.prune_scratch()
            self.assertTrue(case.receipt['cleanup']['scratch']['complete'])
            self.assertTrue(case.receipt['success'])
            self.assertEqual(sorted(p.name for p in case.run.iterdir()), ['manifest.json', 'rights-evidence'])
            self.assertEqual(len(case.receipt['cleanup']['scratch']['retained']['case/rights-evidence']['files']), 4)
            self.assertEqual((case.run / 'rights-evidence/edited' / own.RIGHTS_RELATIVE).read_bytes(), b'edited')
            self.assertEqual(case.receipt['cleanup']['scratch']['planned']['case/edited']['evidence_hashes']['Configuration.xml'], digest(b'full tree'))

    def test_sql_scratch_removes_backup_and_duplicate_rows_but_keeps_failed_readback(self):
        with tempfile.TemporaryDirectory(prefix='own-registry-sql-scratch-') as directory:
            lab = Path(directory)
            case = object.__new__(own.OwnCase)
            case.run = lab / 'case'
            case.run.mkdir()
            case.case_identity = own.path_identity(case.run)
            case.case, case.backend = 'retain-event-change', 'mssql'
            physical = lab / 'sql/12345678'
            physical.mkdir(parents=True)
            case.own_db = SimpleNamespace(directory=physical, id='12345678')
            case.receipt = {'cleanup': {}, 'snapshots': {'before': 'saved'}, 'success': False}
            case.call = lambda *args, **kwargs: None
            case.record = lambda: None
            (physical / 'before-rows.json').write_bytes(b'duplicate')
            (physical / 'failed-catalog.json').write_bytes(b'unconverted evidence')
            (physical / 'apply.bak').write_bytes(b'disposable backup')
            (case.run / 'before.snapshot.json').write_bytes(b'normalized receipt')
            with patch.object(own, 'LAB', lab):
                case.prune_scratch()
            self.assertFalse(physical.exists())
            self.assertFalse(case.receipt['success'])  # never reclassify failed cycle
            self.assertTrue(case.receipt['cleanup']['scratch']['complete'])
            self.assertEqual((case.run / 'diagnostic-failed-catalog.json').read_bytes(), b'unconverted evidence')
            self.assertEqual((case.run / 'before.snapshot.json').read_bytes(), b'normalized receipt')

    def test_cleanup_of_idle_sources_never_touches_database_retained_for_registration(self):
        with tempfile.TemporaryDirectory(prefix='own-registry-retained-db-') as directory:
            lab = Path(directory)
            case = object.__new__(own.OwnCase)
            case.run = lab / 'case'; case.run.mkdir()
            case.case_identity = own.path_identity(case.run)
            case.case, case.backend = 'assigned-role-isolated', 'mssql'
            physical = lab / 'sql/12345678'; physical.mkdir(parents=True)
            case.own_db = SimpleNamespace(directory=physical, id='12345678')
            case.receipt = {'cleanup': {'registration': 'blocked'}, 'snapshots': {}, 'success': False}
            case.call = lambda *args, **kwargs: None
            case.record = lambda: None
            (physical / 'data.mdf').write_bytes(b'owned database retained')
            source = case.run / 'baseline-source'; source.mkdir()
            (source / 'Configuration.xml').write_bytes(b'synthetic source')
            with patch.object(own, 'LAB', lab):
                case.prune_scratch(retain_database=True)
            self.assertFalse(source.exists())
            self.assertEqual((physical / 'data.mdf').read_bytes(), b'owned database retained')
            self.assertFalse(own.cleanup_complete(case.receipt))
            self.assertFalse(case.receipt['cleanup']['scratch']['complete'])
            self.assertEqual(case.receipt['cleanup']['scratch']['removed'], ['case/baseline-source'])


class RoleDisplayReceiptTests(unittest.TestCase):
    def test_synthetic_rights_revoke_isolated_to_one_catalog(self):
        source = (b'<Rights xmlns="http://v8.1c.ru/8.2/roles">'
                  b'<object><name>Configuration.Probe</name><right><name>ThinClient</name><value>true</value></right></object>'
                  b'<object><name>Catalog.CovTemplate</name>'
                  b'<right><name>Read</name>\n<value>true</value></right>'
                  b'<right><name>View</name>\n<value>true</value></right></object></Rights>')
        expected = source.replace(b'<name>Read</name>\n<value>true', b'<name>Read</name>\n<value>false').replace(
            b'<name>View</name>\n<value>true', b'<name>View</name>\n<value>false')
        self.assertEqual(role_display.revoke_synthetic_catalog_rights(source), expected)
        with self.assertRaises(RuntimeError):
            role_display.revoke_synthetic_catalog_rights(source.replace(b'Catalog.CovTemplate', b'Catalog.Other'))

    def test_expected_canonical_revocation_keeps_other_object_bytes(self):
        root = (b'<Rights xmlns="http://v8.1c.ru/8.2/roles">\r\n'
                b'\t<setForNewObjects>false</setForNewObjects>\r\n')
        unrelated = (b'\t<object>\r\n\t\t<name>Configuration.Probe</name>\r\n'
                     b'\t\t<right><name>ThinClient</name><value>true</value></right>\r\n\t</object>\r\n')
        target = (b'\t<object>\r\n\t\t<name>Catalog.CovTemplate</name>\r\n'
                  b'\t\t<right><name>Read</name><value>true</value></right>\r\n'
                  b'\t\t<right><name>View</name><value>true</value></right>\r\n\t</object>\r\n')
        source = root + unrelated + target + b'</Rights>'
        self.assertEqual(role_display.expected_canonical_revocation(source), root + unrelated + b'</Rights>')
        with self.assertRaises(RuntimeError):
            role_display.expected_canonical_revocation(source.replace(b'<setForNewObjects>false', b'<setForNewObjects>true'))

    def test_role_display_proves_only_role_generation_changed(self):
        with tempfile.TemporaryDirectory(prefix='own-role-display-metadata-') as directory:
            root = Path(directory)
            before, after = root / 'before', root / 'after'
            before.mkdir()
            after.mkdir()
            role = '<Metadata name="Role.ProbeViewer" id="00000000-0000-0000-0000-000000000003" configVersion="' + 'b' * 40 + '"/>'
            (before / 'ConfigDumpInfo.xml').write_bytes(config_dump(CONFIGURATION + role))
            (after / 'ConfigDumpInfo.xml').write_bytes(config_dump(CONFIGURATION + role.replace('b' * 40, 'c' * 40)))
            (before / 'Configuration.xml').write_bytes(b'source')
            (after / 'Configuration.xml').write_bytes(b'source')
            profile = own.SQL.fixture.PROFILES[0]
            self.assertEqual(role_display.source(before), role_display.source(after))
            self.assertEqual(role_display.metadata_replay(before, after, profile)['changed_generations'], ['Role.ProbeViewer'])
            (after / 'ConfigDumpInfo.xml').write_bytes(config_dump(CONFIGURATION.replace('a' * 40, 'd' * 40) + role))
            with self.assertRaises(RuntimeError):
                role_display.metadata_replay(before, after, profile)

    def test_optional_rights_metadata_requires_only_the_owner_bound_body(self):
        with tempfile.TemporaryDirectory(prefix='own-optional-role-metadata-') as directory:
            root = Path(directory)
            before, after = root / 'before', root / 'after'
            before.mkdir()
            after.mkdir()
            role_id = '00000000-0000-0000-0000-000000000003'
            role = f'<Metadata name="Role.ProbeViewer" id="{role_id}" configVersion="' + 'b' * 40 + '"/>'
            body = f'<Metadata name="Role.ProbeViewer.Rights" id="{role_id}.0" configVersion="' + 'c' * 40 + '"/>'
            (before / 'ConfigDumpInfo.xml').write_bytes(config_dump(CONFIGURATION + role))
            (after / 'ConfigDumpInfo.xml').write_bytes(config_dump(CONFIGURATION + role + body))
            profile = own.SQL.fixture.PROFILES[0]
            self.assertEqual(role_display.optional_rights_metadata_replay(before, after, profile, True)['rights_identity'], role_id + '.0')
            self.assertFalse(role_display.optional_rights_metadata_replay(after, before, profile, False)['rights_added'])
            (after / 'ConfigDumpInfo.xml').write_bytes(config_dump(CONFIGURATION + role + body.replace('.0"', '.1"')))
            with self.assertRaises(RuntimeError):
                role_display.optional_rights_metadata_replay(before, after, profile, True)
            (after / 'ConfigDumpInfo.xml').write_bytes(config_dump(CONFIGURATION.replace('a' * 40, 'd' * 40) + role + body))
            with self.assertRaises(RuntimeError):
                role_display.optional_rights_metadata_replay(before, after, profile, True)

    def test_optional_body_probe_keeps_session_access_independent(self):
        with tempfile.TemporaryDirectory(prefix='own-optional-role-source-') as directory:
            source = Path(directory)
            role_id = '00000000-0000-4000-8000-000000000003'
            (source / role_display.RIGHTS).parent.mkdir(parents=True)
            (source / role_display.ROLE).write_bytes((
                f'<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Role uuid="{role_id}">'
                '<Properties><Name>ProbeViewer</Name><Synonym/><Comment/></Properties></Role></MetaDataObject>'
            ).encode())
            (source / 'Configuration.xml').write_bytes(b'<ChildObjects>\n\t<Role>ProbeViewer</Role>\n</ChildObjects>')
            root = b'<Rights xmlns="http://v8.1c.ru/8.2/roles">\r\n\t<setForNewObjects>false</setForNewObjects>\r\n'
            session = (b'\t<object>\r\n\t\t<name>Configuration.Probe</name>\r\n'
                       b'\t\t<right><name>ThinClient</name><value>true</value></right>\r\n\t</object>\r\n')
            catalog = (b'\t<object>\r\n\t\t<name>Catalog.CovTemplate</name>\r\n'
                       b'\t\t<right><name>Read</name><value>true</value></right>\r\n'
                       b'\t\t<right><name>View</name><value>true</value></right>\r\n\t</object>\r\n')
            (source / role_display.RIGHTS).write_bytes(root + session + catalog + b'</Rights>')
            expected = role_runtime.optional_catalog_probe(source)
            self.assertEqual(expected, root + catalog + b'</Rights>')
            self.assertEqual((source / role_display.RIGHTS).read_bytes(), expected)
            self.assertEqual((source / 'Roles/ProbeSession/Ext/Rights.xml').read_bytes(), root + session + b'</Rights>')
            self.assertIn(b'<Role>ProbeSession</Role>', (source / 'Configuration.xml').read_bytes())
            self.assertNotIn(role_id.encode(), (source / 'Roles/ProbeSession.xml').read_bytes())
            self.assertIn('Пользователь.Роли.Добавить(Метаданные.Роли.ProbeSession)', role_runtime.optional_module())
            with self.assertRaises(RuntimeError):
                role_runtime.optional_catalog_probe(source)


if __name__ == '__main__':
    unittest.main()
