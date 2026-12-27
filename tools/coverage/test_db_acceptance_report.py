"""In-memory checks for public database acceptance Markdown."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import unittest
from unittest.mock import call, patch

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

    def test_postgres_tree_patch_only_reports_complete_public_reasons(self):
        group = profile("8.3.27.2214", "PostgreSQL", [15])
        self.data["profiles"] = [group]
        group["counts"] = {"unchecked": 1}
        row = group["rows"][0]
        row.update(result="unchecked", exports=dict(initial=dict(
            missing=0, changed=0, extra=0, first=None, config_dump_info=[None, "a" * 64])))
        step = "SQL import: tree patch"
        mismatch = step + ": round-trip mismatch in Catalogs/CovTemplate.xml"
        for reason in (step, mismatch):
            for suffix in ("", " private", "\n", "\nprivate"):
                with self.subTest(reason=reason, suffix=suffix):
                    row["reason"] = reason + suffix
                    text = report.render(self.data)
                    self.assertIn("--build 8.3.27.2214 --engine PostgreSQL --case 15", text)
                    self.assertNotIn("private", text)
                    if suffix:
                        self.assertNotIn(step, text)
                    else:
                        self.assertIn(reason, text)
                        self.assertEqual(text.count(step), 1)
                        self.assertEqual(mismatch in text, reason == mismatch)

    def test_export_difference_precedes_postgres_tree_patch(self):
        group = profile("8.3.27.2214", "PostgreSQL", [15, 16])
        self.data["profiles"] = [group]
        group["counts"] = dict(unchecked=1, failed=1)
        group["rows"][0].update(result="unchecked", reason="SQL import: tree patch")
        group["rows"][1].update(result="failed", exports=dict(initial=dict(
            missing=0, changed=1, extra=0, first=report.pilot.CATALOG,
            expected="a" * 64, actual="b" * 64, config_dump_info=[None, None])))
        text = report.render(self.data)
        self.assertIn(report.pilot.CATALOG, text)
        self.assertIn("--build 8.3.27.2214 --engine PostgreSQL --case 16", text)
        self.assertNotIn("SQL import: tree patch", text)

    def test_matching_exports_count_only_the_stages_actually_compared(self):
        group = profile("8.3.27.2214", "File", [11, 12])
        matched = dict(missing=0, changed=0, extra=0, first=None, config_dump_info=[None, None])
        group["rows"][0].update(result="unchecked", exports=dict(initial=matched))
        group["rows"][1].update(result="refused", exports=dict(initial=matched, after_refusal=matched))
        group["counts"] = dict(unchecked=1, refused=1)
        self.data["profiles"] = [group]
        text = report.render(self.data)
        self.assertIn("| 8.3.27.2214 | File | 2 | 0 | 0 | 0 | 1 | 0 | 0 |", text)
        self.assertIn("| 8.5.1.1529 | PostgreSQL | 0 | 0 | 0 | 0 | 0 | 0 | 0 |", text)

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


class SourceMaps(unittest.TestCase):
    def setUp(self):
        revision, pin = "a" * 40, "b" * 40
        source = dict(revision=revision, gitlink_head=pin, gitlink_index=pin,
                      corpus_head=pin, clean=True)
        self.data = dict(revision=revision, fixtures=pin, binary_sha256="c" * 64,
                         source=source.copy(), end_verified=True, profiles=[], passed=False,
                         p0=dict(passed=False))
        identity = patch.object(report.driver, "source_identity", return_value=source)
        self.identity = identity.start()
        self.addCleanup(identity.stop)
        counts = [(build, n, 49, 0) for build, n in zip(report.pilot.BUILDS, (4243, 4291, 4833))]
        totals = patch.object(report, "source_counts", return_value=counts)
        totals.start()
        self.addCleanup(totals.stop)

    def test_partial_matrix_counts_only_pilot_fields_across_groups(self):
        first = profile("8.3.27.2214", "File", [15, 16, 17, 69, WIDTH - 1])
        first["rows"][1]["result"] = "refused"
        first["rows"][2]["result"] = "unchecked"
        first["counts"] = dict(exact=3, refused=1, unchecked=1)
        second = profile("8.5.1.1529", "PostgreSQL", [0, 2, 40])
        second["rows"][2]["result"] = "failed"
        second["counts"] = dict(exact=2, failed=1)
        self.data["profiles"] = [first, second]
        text = report.source_maps(self.data)
        self.assertEqual(self.identity.call_args_list, [call(self.data["revision"], None, True)] * 2)
        for key in ("revision", "fixtures", "binary_sha256"):
            self.assertIn(self.data[key], text)
        self.assertIn("| 8.3.27.2214 | 146 | 4243 | 49 | 49 | 0 |", text)
        self.assertIn("| Owner | Field | exact | refused | unchecked | failed | not run |", text)
        self.assertIn("| Catalog | CheckUnique | 2 | 1 | 1 | 1 | 112 |", text)
        self.assertIn("| Catalog | Autonumbering | 0 | 0 | 0 | 0 | 117 |", text)
        self.assertIn("| Catalog | CodeLength | 0 | 0 | 0 | 0 | 153 |", text)
        self.assertIn("| Catalog | LevelCount | 0 | 0 | 0 | 0 | 126 |", text)
        self.assertIn("| CommonModule | ClientOrdinaryApplication | 1 | 0 | 0 | 0 | 125 |", text)
        self.assertNotIn("| Comment |", text)
        self.assertNotIn("| CovCombined |", text)

    def test_rejects_source_drift_after_counting(self):
        source = self.data["source"]
        self.identity.side_effect = [source, dict(source, corpus_head="e" * 40)]
        with self.assertRaises(ValueError):
            report.source_maps(self.data)

    def test_rejects_mismatched_or_unverified_sources(self):
        for key, value in (("source", dict(self.data["source"], clean=False)),
                           ("fixtures", "d" * 40), ("end_verified", False), ("end_verified", 1)):
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                report.source_maps({**self.data, key: value})


if __name__ == "__main__":
    unittest.main()
