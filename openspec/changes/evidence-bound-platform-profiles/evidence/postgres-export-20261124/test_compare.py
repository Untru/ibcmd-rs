"""Regression tests for the strict PostgreSQL export-tree comparator."""

from pathlib import Path
import tempfile
import unittest

from compare import compare


class CompareTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(
            prefix="compare-test-", dir=Path(__file__).parent
        )
        root = Path(scratch.name)
        self.addCleanup(lambda: self.assertFalse(root.exists()))
        self.addCleanup(scratch.cleanup)
        self.native = root / "native"
        self.candidate = root / "candidate"
        for tree in (self.native, self.candidate):
            tree.mkdir()
            (tree / "Configuration.xml").write_bytes(b"<configuration/>")
            (tree / "ConfigDumpInfo.xml").write_bytes(b"<dumpinfo/>")

    def test_distinct_identical_exports(self):
        result = compare(self.native, self.candidate)
        self.assertEqual(result["identical"], 2)
        self.assertEqual(result["different"], 0)
        self.assertEqual(result["native_only"], 0)
        self.assertEqual(result["candidate_only"], 0)
        self.assertEqual(result["native_tree"], result["candidate_tree"])

    def test_comparison_requires_distinct_directories(self):
        for alias in (self.native, self.native / ".." / self.native.name):
            with self.subTest(alias=alias):
                with self.assertRaisesRegex(ValueError, "distinct export directories"):
                    compare(self.native, alias)

    def test_compares_every_byte_and_relative_path(self):
        payload = b"a" * (1 << 20)
        (self.native / "common.bin").write_bytes(payload + b"x")
        (self.candidate / "common.bin").write_bytes(payload + b"y")
        (self.native / "native-only.bin").write_bytes(b"n")
        (self.candidate / "candidate-only.bin").write_bytes(b"c")
        result = compare(self.native, self.candidate)
        self.assertEqual(result["identical"], 2)
        self.assertEqual(result["different"], 1)
        self.assertEqual(result["native_only"], 1)
        self.assertEqual(result["candidate_only"], 1)
        self.assertNotEqual(result["native_tree"], result["candidate_tree"])


if __name__ == "__main__":
    unittest.main()
