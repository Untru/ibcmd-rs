"""Regression tests for the independent StdPicture audit tools."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import generate_stdpictures


class StdPictureToolsTest(unittest.TestCase):
    def test_generate_validates_complete_profiles(self):
        with tempfile.TemporaryDirectory() as tmp:
            probe = Path(tmp) / "probe.tsv"
            script = ROOT / "tools/generate_stdpictures.py"
            marker = "00000000-0000-0000-0000-000000000001"
            uuid_row = f'A\t{{"#",{marker},{{4,1,{{0,{marker}}},"",-1,-1,0,0,""}}}}\n'
            code_row = f'B\t{{"#",{marker},{{4,1,{{-10}},"",-1,-1,0,0,""}}}}\n'
            valid = uuid_row + code_row + "END\t2\n"
            for body, error in (
                (valid, None),
                (uuid_row + code_row, "completion marker"),
                (valid.replace("-10", "-2147483649"), "outside i32"),
                (uuid_row + "END\t1\n", "both UUID and code"),
                (valid.replace('4,1', '4,2'), "unsupported serialized picture"),
            ):
                with self.subTest(error=error):
                    probe.write_text(body, encoding="utf-8")
                    result = subprocess.run(
                        [sys.executable, str(script), "generate", str(probe)],
                        capture_output=True, text=True,
                    )
                    if error is None:
                        self.assertEqual(result.returncode, 0, result.stderr)
                        self.assertIn('"StdPicture.A"', result.stdout)
                        self.assertIn('(-10, "StdPicture.B")', result.stdout)
                    else:
                        self.assertNotEqual(result.returncode, 0)
                        self.assertIn(error, result.stderr)
                        self.assertEqual(result.stdout, "")

    def test_prepare_rejects_malformed_sample(self):
        with tempfile.TemporaryDirectory() as tmp:
            sample = Path(tmp) / "incomplete.rs"
            sample.write_text('"StdPicture.UnverifiedName"', encoding="utf-8")
            with patch.object(generate_stdpictures, "help_names", return_value={"CheckAll"}):
                with self.assertRaisesRegex(ValueError, "expected one STANDARD_PICTURES"):
                    generate_stdpictures.prepare(Path(tmp) / "help.hbk", sample, Path(tmp) / "probe.tsv")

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
