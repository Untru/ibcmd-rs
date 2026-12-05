"""In-memory negative controls for the independent spreadsheet proof."""
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import Mock, patch
import uuid
import zlib

SPEC = importlib.util.spec_from_file_location('cycle', Path(__file__).with_name('own-spreadsheet-source-file.py'))
CYCLE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CYCLE)


class Proof(unittest.TestCase):
    def test_owner_descriptor_must_be_exact_authored_common_template(self):
        text = ('\ufeff{1,\r\n{4,\r\n{3,\r\n{1,0,' + CYCLE.IDENTITY + '},"' + CYCLE.NAME + '",{0},"",'
                '0,0,00000000-0000-0000-0000-000000000000,0},0},0}').encode('utf-8')

        def packed(plain):
            encoder = zlib.compressobj(wbits=-15)
            return encoder.compress(plain) + encoder.flush()

        proof = CYCLE.verify_owner_descriptor(packed(text))
        self.assertEqual(proof['identity'], CYCLE.IDENTITY)
        self.assertEqual(proof['name'], CYCLE.NAME)
        self.assertEqual(proof['template_type'], 'SpreadsheetDocument')
        self.assertEqual(proof['plain_sha256'], CYCLE.digest(text))
        for wrong in (text.replace(CYCLE.IDENTITY.encode(), b'01234567-1111-2222-3333-444444444444'),
                      text.replace(CYCLE.NAME.encode(), b'Other'), text.replace(b'},0},0}', b'},4},0}'),
                      text.replace(b'{4,', b'{2,', 1), text.replace(b'{3,', b'{4,', 1),
                      text.replace(b'{0},""', b'{0},"Changed"'), text + b'{0}', b'not a descriptor'):
            with self.subTest(wrong=wrong[:80]), self.assertRaises(RuntimeError):
                CYCLE.verify_owner_descriptor(packed(wrong))
        with self.assertRaises(RuntimeError):
            CYCLE.verify_owner_descriptor(packed(text) + b'trailing')

    def test_raw_artifacts_exact_actual_tree_and_no_links(self):
        root = Path('F:/ibcmd-autonomy-817/witness/case/raw')
        manifest, table = root / 'manifest.json', root / 'Config'
        owner = table / f'{CYCLE.IDENTITY}__part0.bin'
        body = table / f'{CYCLE.IDENTITY}.0__part0.bin'
        root_id, manifest_id = (root, 1, 1), (manifest, 1, 2)
        identities = {root: root_id, manifest: manifest_id, table: (table, 1, 3), owner: (owner, 1, 4), body: (body, 1, 5)}
        directories = {root: [manifest, table], table: [owner, body]}

        def bind(actual, linked=None):
            def identity(path):
                if path == linked:
                    raise RuntimeError('unsafe scratch link')
                return identities[path]
            with patch.object(CYCLE.OWN, 'path_identity', side_effect=identity), \
                    patch.object(type(root), 'iterdir', autospec=True, side_effect=lambda path: iter(actual[path])), \
                    patch.object(type(root), 'is_dir', autospec=True, side_effect=lambda path: path in directories), \
                    patch.object(type(root), 'is_file', autospec=True, side_effect=lambda path: path not in directories):
                return CYCLE.bind_raw_artifacts(root, root_id, CYCLE.IDENTITY + '.0', manifest_id)

        table_id, files = bind(directories)
        self.assertEqual(table_id, identities[table])
        self.assertEqual(files, {f'Config/{owner.name}': identities[owner], f'Config/{body.name}': identities[body]})
        for changed in (directories | {root: [manifest, table, root/'extra']},
                        directories | {table: [owner, body, table/'extra.bin']},
                        directories | {table: [body]}):
            with self.assertRaises(RuntimeError):
                bind(changed)
        for linked in (root, manifest, table, owner, body):
            with self.subTest(linked=linked), self.assertRaises(RuntimeError):
                bind(directories, linked)

    def test_raw_selected_body_requires_exact_documented_owner_pair(self):
        owner, body = CYCLE.IDENTITY, CYCLE.IDENTITY + '.0'
        payloads = {owner: b'descriptor', body: b'body', 'versions': b'versions'}

        def manifest(names):
            return {'subprocess_journal': [], 'tables': [{'table': 'Config', 'rows': [
                {'file_name': name, 'part_no': 0, 'data_size': len(payloads[name]),
                 'binary_bytes': len(payloads[name]), 'binary_path': f'Config/{name}__part0.bin'}
                for name in names]}]}

        def read(relative):
            return {f'Config/{name}__part0.bin': content for name, content in payloads.items()}[relative]

        self.assertEqual(CYCLE.verify_raw_manifest(manifest([owner, body]), body, read),
                         {owner: payloads[owner], body: payloads[body]})
        self.assertEqual(CYCLE.verify_raw_manifest(manifest(['versions']), 'versions', read),
                         {'versions': payloads['versions']})
        for names in ([body], [owner], [owner, body, 'versions'], [owner, owner, body]):
            with self.subTest(names=names), self.assertRaises(RuntimeError):
                CYCLE.verify_raw_manifest(manifest(names), body, read)
        for field, value in [('binary_path', '../other.bin'), ('part_no', 1), ('data_size', 0), ('binary_bytes', 1)]:
            invalid = manifest([owner, body])
            invalid['tables'][0]['rows'][1][field] = value
            with self.subTest(field=field), self.assertRaises(RuntimeError):
                CYCLE.verify_raw_manifest(invalid, body, read)
        invalid = manifest([owner, body])
        invalid['subprocess_journal'] = [{'unexpected': 'process'}]
        with self.assertRaises(RuntimeError):
            CYCLE.verify_raw_manifest(invalid, body, read)
        with self.assertRaises(RuntimeError):
            CYCLE.verify_raw_manifest(manifest([owner, body]), body, lambda _: b'')

    def test_profile_specific_palette_namespace(self):
        old = CYCLE.document(False, rows=3, cell_size=24)
        modern = CYCLE.document(False, rows=3, cell_size=24, palette=True)
        self.assertIn(CYCLE.PALETTE_NS, modern)
        self.assertTrue(CYCLE.verify_document(modern, False, rows=3, cell_size=24, palette=True)['exact_canonical_bytes'])
        with self.assertRaises(RuntimeError):
            CYCLE.verify_document(old, False, rows=3, cell_size=24, palette=True)
        with self.assertRaises(RuntimeError):
            CYCLE.verify_document(modern, False, rows=3, cell_size=24, palette=False)

    def test_complete_authored_document_and_single_edit(self):
        for edited in (False, True):
            data = CYCLE.document(edited, rows=3, cell_size=24)
            result = CYCLE.verify_document(data, edited, rows=3, cell_size=24)
            self.assertEqual(result['rows'], 3)
            self.assertEqual(result['text_bytes'], 72 if edited else 48 + len(b'Previous cell'))

    def test_every_cell_and_document_field_is_checked(self):
        data = CYCLE.document(False, rows=3, cell_size=24)
        for old, new in [
            (b'Previous cell', b'WRONG'), (b'x' * 24, b'y' * 24),
            (b'<index>1</index>', b'<index>2</index>'),
            (b'<v8:lang>ru</v8:lang>', b'<v8:lang>en</v8:lang>'),
            (b'<code>Russian</code>', b'<code>English</code>'),
            (b'<description>Russian</description>', b'<description/>'),
            (b'<f>0</f>', b'<f>1</f>'), (b'<width>72</width>', b'<width>73</width>'),
            (b'<vgRows>0</vgRows>', b'<vgRows>1</vgRows>'),
            (b'<rowsItem>', b'<rowsItem unknown="true">'),
            (b'</document>', b'<unknown/></document>'),
            (b'</document>', b''),
        ]:
            with self.subTest(field=old), self.assertRaises(RuntimeError):
                CYCLE.verify_document(data.replace(old, new, 1), False, rows=3, cell_size=24)
        with self.assertRaises(RuntimeError):
            CYCLE.verify_document(CYCLE.document(False, rows=2, cell_size=24), False, rows=3, cell_size=24)

    def test_xml_declaration_is_not_an_arbitrary_processing_instruction(self):
        original = CYCLE.document(False, rows=3, cell_size=24)
        declaration = b'<?xml version="1.0" encoding="UTF-8"?>'
        for wrong in (b'<?other?>', b'<?xml version="1.0" encoding="windows-1252"?>',
                      b'', declaration + b'<?other?>'):
            with self.subTest(declaration=wrong), self.assertRaises(RuntimeError):
                CYCLE.verify_document(original.replace(declaration, wrong, 1), False, rows=3, cell_size=24)

    def test_unrelated_source_is_not_taught_from_export(self):
        expected = {'Configuration.xml': b'authored', 'Languages/r.xml': b'unchanged',
                    CYCLE.BODY: CYCLE.document(False, rows=3, cell_size=24)}
        CYCLE.verify_sources(expected, expected, False, rows=3, cell_size=24)
        for changed in ({'Configuration.xml': b'actual'}, {'extra.xml': b'unknown'},
                        {CYCLE.BODY: CYCLE.document(True, rows=3, cell_size=24)}):
            with self.assertRaises(RuntimeError):
                CYCLE.verify_sources(expected | changed, expected, False, rows=3, cell_size=24)
        with self.assertRaises(RuntimeError):
            CYCLE.verify_sources({k: v for k, v in expected.items() if k != 'Languages/r.xml'}, expected,
                                 False, rows=3, cell_size=24)

    def test_deflate_must_be_complete_with_no_trailing_member(self):
        encoder = zlib.compressobj(wbits=-15)
        data = encoder.compress(b'generated test' * 12) + encoder.flush()
        self.assertEqual(CYCLE.inflate_complete(data, 1000), b'generated test' * 12)
        for invalid in (data[:-1], data + b'extra', data + data):
            with self.assertRaises(RuntimeError):
                CYCLE.inflate_complete(invalid, 1000)
        with self.assertRaises(RuntimeError):
            CYCLE.inflate_complete(data, 8)

    def test_raw_proof_rejects_wrong_count_and_language(self):
        # Synthetic verifier inputs only; these are not complete MOXCEL
        # documents, and never constitute a database parity witness.
        def packed(plain):
            encoder = zlib.compressobj(wbits=-15)
            return encoder.compress(plain) + encoder.flush()

        plain = CYCLE.MOXCEL_PREFIX + (b'x' * CYCLE.CELL_SIZE + b',') * (CYCLE.ROWS - 1) + b'Previous cell'
        proof = CYCLE.verify_raw(packed(plain), False)
        self.assertGreater(proof['plain_bytes'], CYCLE.LEGACY_BYTES)
        for changed in (plain.replace(CYCLE.LANGUAGE_WIRE, CYCLE.LANGUAGE_WIRE.replace(b',0,1,', b',1,1,')),
                        plain.replace(b'Previous cell', b'Wrong'), plain.replace(b'x' * CYCLE.CELL_SIZE, b'y', 1)):
            with self.assertRaises(RuntimeError):
                CYCLE.verify_raw(packed(changed), False)
        with self.assertRaises(RuntimeError):
            CYCLE.verify_raw(packed(CYCLE.MOXCEL_PREFIX), False)

    def test_cdi_requires_complete_parent_and_version_presence_and_raw_binding(self):
        identity = CYCLE.IDENTITY
        body_key = f'CommonTemplate.{CYCLE.NAME}.Template'
        expected = {body_key: (identity + '.0', None, True)}
        version = uuid.UUID('11feddba-1111-2222-3333-444444444444')
        stored = {identity + '.0': version.bytes_le.hex() + '00000000'}
        versions = {body_key: next(iter(stored.values()))}
        CYCLE.bind_cdi(expected, versions, expected, stored)
        for altered_id in ((identity + '.0', 'CommonTemplate.Other', True), (identity + '.0', None, False)):
            with self.assertRaises(RuntimeError):
                CYCLE.bind_cdi({body_key: altered_id}, versions, expected, stored)
        for wrong in ({body_key: 'f' * 40}, {body_key: None}):
            with self.assertRaises(RuntimeError):
                CYCLE.bind_cdi(expected, wrong, expected, stored)
        with self.assertRaises(RuntimeError):
            CYCLE.bind_cdi(expected, versions, expected, stored | {'unrelated': 'f' * 40})

    def test_versions_count_generation_and_no_duplicates_or_tail(self):
        name = CYCLE.IDENTITY + '.0'
        generation = '12345678-1234-1234-1234-123456789012'
        version = '01234567-89ab-cdef-0123-456789abcdef'
        services = ''.join(f',"{service}",{version}' for service in ('root', 'version', 'versions'))
        raw = f'\ufeff{{1,5,"",{generation},"{name}",{version}{services}}}'.encode()
        self.assertEqual(CYCLE.parse_versions(raw), {name: uuid.UUID(version).bytes_le.hex() + '00000000'})
        for changed in (raw.replace(b'{1,5,', b'{1,4,'), raw.replace(b'{1,5,', b'{1,6,'),
                        raw.replace(b'""', b'"not-first"'), raw + b'junk',
                        raw[:-1] + f',"{name}",{version}}}'.encode(), raw.replace(version.encode(), b'bad'),
                        raw.replace(version.encode(), b'00000000-0000-0000-0000-000000000000'), b'\xff'):
            with self.assertRaises(RuntimeError):
                CYCLE.parse_versions(changed)
        missing = raw.replace(f',"versions",{version}'.encode(), b'').replace(b'{1,5,', b'{1,4,')
        with self.assertRaises(RuntimeError):
            CYCLE.parse_versions(missing)

    def test_version_delta_only_changes_body(self):
        key = f'CommonTemplate.{CYCLE.NAME}.Template'
        old = {key: 'a' * 40, 'Language.Ru': 'b' * 40}
        changed = {key: 'c' * 40, 'Language.Ru': 'b' * 40}
        CYCLE.verify_version_delta(old, changed)
        for incorrect in (old, changed | {'Language.Ru': 'a' * 40}, {key: changed[key]}):
            with self.assertRaises(RuntimeError):
                CYCLE.verify_version_delta(old, incorrect)

    def test_absence_uses_lstat_and_saved_directory_identity(self):
        path = Mock()
        path.exists.return_value = False  # Dangling link must not be absent.
        path.lstat.return_value = object()
        with self.assertRaises(RuntimeError):
            CYCLE.require_absent(path)
        path.lstat.side_effect = FileNotFoundError
        CYCLE.require_absent(path)

        parent = Path('F:/ibcmd-autonomy-817/witness')
        child = parent / 'db'
        old_parent, old_child = (parent, 1, 2), (child, 1, 3)
        with patch.object(CYCLE.OWN, 'path_identity', side_effect=[old_parent, (child, 1, 4)]), \
                patch.object(type(child), 'is_dir', return_value=True):
            with self.assertRaises(RuntimeError):
                CYCLE.bind_direct(child, old_parent, directory=True, saved=old_child)

    def test_preparation_failure_records_case_without_deleting_unowned_target(self):
        root = Path('F:/ibcmd-autonomy-817/witness')
        identity = (root, 1, 2)
        manifest = {'cases': []}
        seen = []
        def record(*_):
            seen.append(len(manifest['cases']))
        with patch.object(CYCLE.shutil, 'disk_usage', return_value=Mock(free=CYCLE.SQL.RESERVE + CYCLE.PEAK)), \
                patch.object(CYCLE.SQL, 'save', side_effect=record), \
                patch.object(CYCLE.OWN, 'path_identity', return_value=identity), \
                patch.object(CYCLE, 'require_absent'), \
                patch.object(type(root), 'mkdir', side_effect=RuntimeError('prepare failed')), \
                patch.object(CYCLE.OWN, 'remove_verified_scratch') as remove:
            self.assertFalse(CYCLE.run_case(Mock(), root, identity, '8.3.27.2214', manifest, {}, {}))
            remove.assert_not_called()
        self.assertEqual(seen[0], 1)
        self.assertEqual(manifest['cases'][0]['error'], 'prepare failed')
        self.assertTrue(manifest['cases'][0]['cleanup']['complete'])
        self.assertEqual(manifest['cases'][0]['cleanup']['removed_bytes'], 0)

    def test_bound_partial_scratch_cleaned_but_unbound_partial_retained(self):
        root = Path('F:/ibcmd-autonomy-817/witness')
        work = root / 'file-8.3.27.2214'
        root_id, work_id = (root, 1, 2), (work, 1, 3)
        inventory = {'files': 0, 'bytes': 0, 'evidence_hashes': {}}
        for bind in (True, False):
            manifest = {'cases': []}
            with self.subTest(bind=bind), \
                    patch.object(CYCLE.shutil, 'disk_usage', return_value=Mock(free=CYCLE.SQL.RESERVE + CYCLE.PEAK)), \
                    patch.object(CYCLE.SQL, 'save'), patch.object(CYCLE.OWN, 'path_identity', side_effect=lambda path: work_id if path == work else root_id), \
                    patch.object(CYCLE, 'require_absent'), \
                    patch.object(type(root), 'mkdir', side_effect=[None, RuntimeError('prepare tmp failed')]), \
                    patch.object(type(root), 'iterdir', return_value=iter(())), \
                    patch.object(CYCLE, 'bind_direct', side_effect=[work_id] if bind else RuntimeError('unknown identity')), \
                    patch.object(CYCLE.OWN, 'scratch_inventory', return_value=(work_id, inventory)), \
                    patch.object(CYCLE.subprocess, 'run'), patch.object(CYCLE.OWN, 'remove_verified_scratch') as remove:
                self.assertFalse(CYCLE.run_case(Mock(), root, root_id, '8.3.27.2214', manifest, {}, {}))
                if bind:
                    remove.assert_called_once_with(work, root_id, work_id)
                else:
                    remove.assert_not_called()
                    self.assertIn('retain untouched', manifest['cases'][0]['cleanup']['error'])
                self.assertEqual(manifest['cases'][0]['cleanup']['complete'], bind)

    def test_registered_file_and_pending_path_cannot_be_rebound_during_check(self):
        work = Path('F:/ibcmd-autonomy-817/witness/case')
        db, file = work / 'db', work / 'db' / '1Cv8.1CD'
        wi, di, fi = (work, 1, 2), (db, 1, 3), (file, 1, 4)
        missing = work / 'out'
        with patch.object(CYCLE, 'bind_direct', side_effect=[di, RuntimeError('file identity drift')]) as bind, \
                patch.object(CYCLE, 'require_absent'):
            with self.assertRaisesRegex(RuntimeError, 'file identity drift'):
                CYCLE.verify_registered(work, wi, {db: di}, {file: fi}, {missing})
            self.assertEqual(bind.call_args_list[-1].kwargs['saved'], fi)
        with patch.object(CYCLE, 'bind_direct', side_effect=[di, fi]), \
                patch.object(CYCLE, 'require_absent', side_effect=RuntimeError('unbound output')):
            with self.assertRaisesRegex(RuntimeError, 'unbound output'):
                CYCLE.verify_registered(work, wi, {db: di}, {file: fi}, {missing})
        with patch.object(CYCLE, 'bind_direct', side_effect=[di, fi]), \
                patch.object(CYCLE, 'require_absent'), patch.object(type(work), 'iterdir', return_value=iter((db, missing))):
            with self.assertRaisesRegex(RuntimeError, 'unregistered direct child'):
                CYCLE.verify_registered(work, wi, {db: di}, {file: fi}, set())

    def test_cleanup_never_erases_drifted_registered_directory(self):
        root = Path('F:/ibcmd-autonomy-817/witness')
        work = root / 'file-8.3.27.2214'
        tmp = work / 'tmp'
        root_id, work_id, tmp_id = (root, 1, 2), (work, 1, 3), (tmp, 1, 4)
        manifest = {'cases': []}
        with patch.object(CYCLE.shutil, 'disk_usage', return_value=Mock(free=CYCLE.SQL.RESERVE + CYCLE.PEAK)), \
                patch.object(CYCLE.SQL, 'save'), \
                patch.object(CYCLE.OWN, 'path_identity', side_effect=lambda path: work_id if path == work else root_id), \
                patch.object(CYCLE, 'require_absent'), \
                patch.object(type(root), 'mkdir', side_effect=[None, None, RuntimeError('prepare data failed')]), \
                patch.object(CYCLE, 'bind_direct', side_effect=[work_id, tmp_id, RuntimeError('saved child identity changed')]), \
                patch.object(CYCLE.OWN, 'scratch_inventory') as inventory, \
                patch.object(CYCLE.OWN, 'remove_verified_scratch') as remove:
            self.assertFalse(CYCLE.run_case(Mock(), root, root_id, '8.3.27.2214', manifest, {}, {}))
            inventory.assert_not_called()
            remove.assert_not_called()
        self.assertFalse(manifest['cases'][0]['cleanup']['complete'])
        self.assertIn('saved child identity changed', manifest['cases'][0]['cleanup']['error'])


if __name__ == '__main__':
    unittest.main()
