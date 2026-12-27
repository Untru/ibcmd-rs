"""In-memory checks for public database acceptance Markdown."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import db_acceptance_report as report


WIDTH = len(list(report.driver.cases())) + 1
SIZE = len(report.GROUPS) * WIDTH


def profile(build, engine, indexes):
    rows = [dict(build=build, engine=engine, case=report.CASES[i], result="exact", exports={},
                 replay=["--build", build, "--engine", engine, "--case", str(i)])
            for i in indexes]
    return dict(build=build, engine=engine, rows=rows, counts={"exact": len(rows)})


class AcceptanceReport(unittest.TestCase):
    def setUp(self):
        self.group = profile("8.3.27.2214", "File", [12])
        self.row = self.group["rows"][0]
        self.data = dict(passed=False, profiles=[self.group], p0=dict(passed=False))

    def test_filtered_report_distinguishes_not_run_and_unchecked(self):
        self.row.update(result="unchecked", reason="private detail")
        self.group["counts"] = {"unchecked": 1}
        output = StringIO()
        with patch("sys.argv", ["report", "private.json"]), \
                patch.object(Path, "read_bytes", return_value=json.dumps(self.data).encode()), \
                redirect_stdout(output):
            report.main()
        text = output.getvalue()
        self.assertIn(f"partial (1/{SIZE} rows)", text)
        self.assertIn(f"| 8.3.27.2214 | File | 0 | 0 | 1 | 0 | {WIDTH - 1} |", text)
        self.assertIn(f"| 8.5.1.1529 | PostgreSQL | 0 | 0 | 0 | 0 | {WIDTH} |", text)
        self.assertIn("No P0 counts supplied", text)
        self.assertNotIn("private", text)
        self.assertIn("--build 8.3.27.2214 --engine File --case 12", text)

    def test_file_differences_and_dump_info_have_separate_counts(self):
        self.group["counts"] = {"failed": 1}
        self.row.update(result="failed", cleanup={"path": "private"}, reason="private")
        self.row["exports"] = {
            "initial": dict(missing=0, changed=0, extra=0, first=None,
                            config_dump_info=[None, "a" * 64]),
            "after_refusal": dict(missing=1, changed=2, extra=3, first=report.pilot.CATALOG,
                                  expected="a" * 64, actual="b" * 64,
                                  config_dump_info=["a" * 64, "b" * 64]),
        }
        text = report.render(self.data)
        self.assertIn("| 8.3.27.2214 | File | 1 | 2 | 3 | 0 | 0 | 1 | 0 | 1 |", text)
        self.assertIn(report.pilot.CATALOG, text)
        self.assertIn("a" * 64, text)
        self.assertIn("b" * 64, text)
        self.assertIn("--build 8.3.27.2214 --engine File --case 12", text)
        self.row["exports"]["after_refusal"]["first"] = "private/extra.xml"
        self.assertNotIn("private", report.render(self.data))

    def test_dump_info_alone_keeps_the_refusal_and_replay(self):
        self.group["counts"] = {"refused": 1}
        self.row.update(result="refused", exports=dict(initial=dict(
            missing=0, changed=0, extra=0, first=None, config_dump_info=[None, "a" * 64])))
        text = report.render(self.data)
        self.assertIn("| File | 0 | 1 | 0 | 0 |", text)
        self.assertIn("ConfigDumpInfo.xml · expected absent", text)
        self.assertIn("--build 8.3.27.2214 --engine File --case 12", text)

    def test_complete_coverage_does_not_override_driver_or_p0(self):
        self.data["profiles"] = [profile(b, e, range(len(report.CASES))) for b, e in report.GROUPS]
        targets = dict(catalog_update=48, module_update=24, comment_update=3,
                       cf_create=33, file_create=33, native_xml=256)
        self.data["p0"] = dict(passed=False, targets=targets, counts=dict(targets, catalog_update=0),
                               saved_cf_reversals=0)
        text = report.render(self.data)
        self.assertIn(f"complete ({SIZE}/{SIZE} rows)", text)
        self.assertIn("Driver passed = `false`", text)
        self.assertIn("P0 passed = `false`", text)
        self.assertIn("| catalog_update | 0 | 48 |", text)
        self.assertIn("| native_xml | 256 | 256 |", text)
        self.assertIn("Exact saved CF reversals = 0", text)

    def test_extension_must_match_the_current_case_number(self):
        group = profile("8.5.1.1150", "MSSQL", [WIDTH - 1])
        row = group["rows"][0]
        row.update(result="unchecked", reason="private")
        group["counts"] = {"unchecked": 1}
        self.data["profiles"] = [group]
        self.assertIn(f"--build 8.5.1.1150 --engine MSSQL --case {WIDTH - 1}",
                      report.render(self.data))
        row["replay"][-1] = str(WIDTH - 2)
        with self.assertRaises(ValueError):
            report.render(self.data)

    def test_malformed_replay_and_duplicate_rows_cannot_fill_gaps(self):
        self.row["replay"].append("--private-option")
        with self.assertRaises(ValueError):
            report.render(self.data)
        self.row["replay"].pop()
        self.row["replay"][-1] = "13"
        with self.assertRaises(ValueError):
            report.render(self.data)
        self.row["replay"][-1] = "12"
        self.group["rows"].append(self.row)
        self.group["counts"] = {"exact": 2}
        with self.assertRaises(ValueError):
            report.render(self.data)


if __name__ == "__main__":
    unittest.main()
