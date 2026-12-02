"""Regression tests for the independent StdPicture audit tools."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]


class StdPictureToolsTest(unittest.TestCase):
    def test_compare_reads_canonical_shared_vocabulary(self):
        with tempfile.TemporaryDirectory() as tmp:
            sample = Path(tmp) / "sample.rs"
            sample.write_text(
                'const STANDARD_PICTURES: &[(&str, &str)] = &['
                '("093dd4ed-e03c-4fc6-a95a-01f51379cccf", "StdPicture.ActivateTask"),];\n'
                'const STANDARD_PICTURE_CODES: &[(i32, &str)] = &['
                '(-10, "StdPicture.CheckAll"),];\n',
                encoding="utf-8",
            )
            result = subprocess.run(
                [sys.executable, str(ROOT / "tools/compare_stdpictures.py"), str(sample)],
                check=True, capture_output=True, text=True,
            )
            report = json.loads(result.stdout)
            for kind in ("uuid", "code"):
                self.assertEqual(report[kind]["exact"], 1)
                self.assertEqual(report[kind]["sample_minus_repo"], [])

    def test_prepare_rejects_existing_tsv_before_reading_help(self):
        with tempfile.TemporaryDirectory() as tmp:
            stale = Path(tmp) / "old.tsv"
            stale.write_text("END\t0\n", encoding="utf-8")
            result = subprocess.run(
                [sys.executable, str(ROOT / "tools/generate_stdpictures.py"), "prepare",
                 str(Path(tmp) / "unused.hbk"), str(stale)],
                capture_output=True, text=True,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("probe output already exists", result.stderr)
            self.assertEqual(stale.read_text(encoding="utf-8"), "END\t0\n")


if __name__ == "__main__":
    unittest.main()
