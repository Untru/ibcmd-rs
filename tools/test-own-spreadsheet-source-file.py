"""In-memory negative controls for the independent spreadsheet proof."""
import importlib.util
from pathlib import Path
import unittest
import zlib

SPEC = importlib.util.spec_from_file_location('cycle', Path(__file__).with_name('own-spreadsheet-source-file.py'))
CYCLE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CYCLE)


class Proof(unittest.TestCase):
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


if __name__ == '__main__':
    unittest.main()
