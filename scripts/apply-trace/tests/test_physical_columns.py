"""Actual verifier controls for complete SQL column inventories; no SQL/native."""
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_physical as V  # noqa: E402

KNOWN = ['FileName', 'PartNo', 'Creation', 'Modified', 'Attributes', 'DataSize', 'BinaryData']


class PhysicalColumnsTest(unittest.TestCase):
    def verify(self, columns, extra_rows=''):
        with tempfile.TemporaryDirectory(prefix='physical-columns-', dir=os.environ.get('TMPDIR')) as folder:
            root = Path(folder)
            (root/'physical').mkdir()
            (root/'meta.json').write_text(json.dumps(dict(
                strict_physical=True, physical_format='file-parts-v1', blob_store=str(root/'blobs'),
                physical_tables={'Config': dict(rows=0, files=0, payload_bytes=0)})), encoding='utf-8')
            (root/'columns.tsv').write_text('schema\ttable\tcolumn\n'+''.join(
                'dbo\tConfig\t'+column+'\n' for column in columns)+extra_rows, encoding='utf-8')
            (root/'physical/Config.tsv').write_text('\t'.join(V.HEADER)+'\n', encoding='utf-8')
            return V.verify_snapshot(root)

    def test_exact_seven_and_reordered_inventory_are_supported(self):
        for columns in (KNOWN, list(reversed(KNOWN))):
            with self.subTest(columns=columns):
                self.assertEqual(self.verify(columns)['status'], 'verified')

    def test_extra_or_missing_file_column_is_refused_even_with_zero_rows(self):
        variants = [KNOWN+['UnrecordedHeader'], ['FileName', 'PartNo', 'BinaryData']]
        variants += [[name for name in KNOWN if name != missing]
                     for missing in ['Creation', 'Modified', 'Attributes', 'DataSize']]
        for columns in variants:
            with self.subTest(columns=columns):
                with self.assertRaisesRegex(ValueError, 'exactly the seven distinct'):
                    self.verify(columns)

    def test_duplicate_column_rows_are_refused(self):
        for duplicate in KNOWN:
            with self.subTest(duplicate=duplicate):
                with self.assertRaisesRegex(ValueError, 'exactly the seven distinct'):
                    self.verify(KNOWN+[duplicate])

    def test_interleaved_extra_column_cannot_escape_inventory(self):
        with self.assertRaisesRegex(ValueError, 'exactly the seven distinct'):
            self.verify(KNOWN, 'dbo\tGeneric\tOther\ndbo\tConfig\tUnrecordedHeader\n')

    def test_non_file_service_layout_keeps_its_existing_scope(self):
        self.assertEqual(self.verify(KNOWN, 'dbo\tGeneric\tOther\ndbo\tGeneric\tBinaryData\n')['status'], 'verified')

    def test_unknown_header_canonical_type_remains_refused(self):
        row = dict(header_types='System.String,System.DateTime,System.Int32,System.Int32',
                   Creation='2026-12-01T00:00:00.0000000', Modified='2026-12-01T00:00:00.0000000',
                   Attributes='0', DataSize='0')
        with self.assertRaisesRegex(ValueError, 'unsupported physical header type'):
            V.row_digest(row)


if __name__ == '__main__':
    unittest.main()
