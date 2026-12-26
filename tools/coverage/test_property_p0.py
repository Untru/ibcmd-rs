"""Offline acceptance checks for the explicit #1437 controls."""
from contextlib import nullcontext, redirect_stderr, redirect_stdout
from dataclasses import asdict
from io import StringIO
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import property_pilot as pilot


def profiles():
    def measurement(case):
        row = dict(asdict(case), result="exact")
        if case.operation == "saved_cf" and case.new is not None and not case.unchanged:
            row["reverse"] = {"result": "exact"}
        return row

    return [
        dict(build=build, cases=[measurement(c) for c in pilot.cases()],
             comment_control=dict(asdict(pilot.COMMENT), result="exact"),
             independent=dict(matched_native_xml={"Catalogs": catalogs, "CommonModules": 12}))
        for build, catalogs in zip(pilot.BUILDS, (74, 67, 79), strict=True)
    ]


class PropertyP0Tests(unittest.TestCase):
    def test_comment_edit_changes_only_the_catalog_comment(self):
        source = b"<Properties>\r\n\t<Comment/>\r\n\t<CodeLength>9</CodeLength>\r\n</Properties>"
        tree = Path("input")
        with patch.object(Path, "read_bytes", return_value=source), \
                patch.object(Path, "write_bytes", autospec=True) as write:
            pilot.edit(tree, pilot.COMMENT)
        self.assertTrue(pilot.COMMENT.new)
        comment = f"<Comment>{pilot.COMMENT.new}</Comment>".encode()
        write.assert_called_once_with(tree / pilot.CATALOG, source.replace(b"<Comment/>", comment))

    def test_only_explicit_controls_count(self):
        reports = profiles()
        for report in reports:
            for row in report["cases"]:
                if row["new"] is None:
                    row["result"] = "changed"
                elif row["old"] == row["new"] and row["operation"].endswith("_cf"):
                    row.update(result="refused", error={"code": "no_changes"})
            report["reset_probes"] = [dict(asdict(c), result="refused") for c in pilot.reset_probes()]
        result = pilot.check_p0(reports)
        self.assertTrue(result["passed"])
        self.assertEqual(result["failures"], [])
        self.assertEqual(result["saved_cf_reversals"], 15)
        self.assertEqual(result["counts"], {
            "catalog_update": 48, "module_update": 24, "comment_update": 3,
            "cf_create": 33, "file_create": 33, "native_xml": 256,
        })

    def test_each_saved_edit_requires_an_exact_reverse(self):
        reports = profiles()
        for profile, status in zip(reports, (None, "changed", "refused"), strict=True):
            for row in profile["cases"]:
                if "reverse" not in row:
                    continue
                with self.subTest(build=profile["build"], field=row["field"], status=status):
                    original = row.pop("reverse")
                    if status:
                        row["reverse"] = {"result": status}
                    result = pilot.check_p0(reports)
                    row["reverse"] = original
                    self.assertFalse(result["passed"])
                    self.assertEqual(result["counts"], result["targets"])
                    self.assertEqual(result["saved_cf_reversals"], 14)
                    failure, = result["failures"]
                    for detail in (profile["build"], row["field"], "reverse"):
                        self.assertIn(detail, failure)

    def test_reverse_load_uses_edited_cf_and_restores_original_tree(self):
        case = pilot.Case("saved_cf", "CodeLength", "9", "11")
        original = b"<Properties>\n<CodeLength>9</CodeLength>\n</Properties>"

        def simulate(binary, work, command, verb, source, output, *args, measure=False):
            if verb == "load":
                self.assertEqual(work / args[args.index("--base") + 1], work / "out.cf")
                restored = (work / source / case.path).read_bytes()
                self.assertEqual(restored, original)
                (work / output).write_bytes(restored)
            else:
                self.assertEqual(verb, "export")
                path = work / output / case.path
                path.parent.mkdir(parents=True)
                path.write_bytes((work / source).read_bytes())

        with tempfile.TemporaryDirectory() as directory, patch.object(pilot, "run", simulate):
            work = Path(directory)
            path = work / "after" / case.path
            path.parent.mkdir(parents=True)
            path.write_bytes(original)
            prior = pilot.tree_digest(work / "after")
            edited = original.replace(b">9<", b">11<")
            path.write_bytes(edited)
            (work / "out.cf").write_bytes(edited)
            result = pilot.reverse_saved("unused", work, pilot.BUILDS[0], case, prior)
            self.assertEqual(result["result"], "exact")
            self.assertEqual(result["output_sha256"], prior)

    def test_divergent_and_refused_controls_identify_build_and_field(self):
        reports = profiles()
        row = next(r for r in reports[0]["cases"] if r["operation"] == "saved_cf"
                   and r["field"] == "CodeLength" and r["new"] == "11")
        row["result"] = "changed"
        del row["reverse"]
        reports[1]["comment_control"]["result"] = "refused"
        result = pilot.check_p0(reports)
        self.assertFalse(result["passed"])
        self.assertEqual(result["counts"]["catalog_update"], 47)
        self.assertEqual(result["counts"]["comment_update"], 2)
        self.assertEqual(len(result["failures"]), 2)
        for build, field in [(pilot.BUILDS[0], "CodeLength"), (pilot.BUILDS[1], "Comment")]:
            self.assertTrue(any(build in f and field in f for f in result["failures"]), result)

    def test_incomplete_or_duplicate_profiles(self):
        first, second, third = profiles()
        for reports in ([first, second], [first, first, third]):
            with self.assertRaises(ValueError):
                pilot.check_p0(reports)

    def test_incomplete_or_duplicate_controls(self):
        reports = profiles()
        rows = reports[0]["cases"]
        # Two explicit module creations differ only in Server.
        first, second = (r for r in rows if r["operation"] == "new_cf"
                         and r["field"] == pilot.CLIENT and r["new"] == "true")
        rows.remove(first)
        with self.assertRaises(ValueError):
            pilot.check_p0(reports)
        rows.append(second)
        with self.assertRaises(ValueError):
            pilot.check_p0(reports)

    def test_native_xml_counts_are_per_profile(self):
        reports = profiles()
        reports[0]["independent"], reports[1]["independent"] = (
            reports[1]["independent"], reports[0]["independent"])
        with self.assertRaises(ValueError):
            pilot.check_p0(reports)

    def test_require_p0_preserves_measurements_and_reports_exit_status(self):
        args = ["pilot", "unused", "unused.json", "--sha256", "0" * 64, "--require-p0"]
        for scenario in ("complete", "missing", "duplicate", "missing comment"):
            with self.subTest(scenario=scenario):
                reports = profiles()
                rows = reports[0]["cases"]
                field = "Comment" if scenario == "missing comment" else rows[0]["field"]
                if scenario == "missing":
                    rows.pop(0)
                elif scenario == "duplicate":
                    rows.append(rows[0])
                elif scenario == "missing comment":
                    del reports[0]["comment_control"]
                output = StringIO()
                with (patch("sys.argv", args), redirect_stdout(StringIO()),
                      patch.object(Path, "exists", return_value=False),
                      patch.object(Path, "open", return_value=nullcontext(output)),
                      patch.object(pilot, "digest", return_value="0" * 64),
                      patch.object(pilot.subprocess, "check_output", return_value="ibcmd-rs test"),
                      patch.object(pilot, "check_identity"), patch.object(pilot, "git", return_value="rev"),
                      patch.object(pilot, "profile", side_effect=reports) as measure):
                    try:
                        status = pilot.main() or 0
                    except SystemExit as exit_:
                        status = exit_.code
                passed = scenario == "complete"
                self.assertEqual(status, 0 if passed else 1)
                self.assertTrue(all(call.kwargs["require_p0"] for call in measure.call_args_list))
                report = json.loads(output.getvalue())
                self.assertEqual(report["profiles"], reports)
                self.assertIs(report["p0"]["passed"], passed)
                if not passed:
                    self.assertTrue(any(pilot.BUILDS[0] in f and field in f for f in report["p0"]["failures"]))

    def test_partial_check_rejected_before_running_binary(self):
        args = ["pilot", "unused", "unused.json", "--sha256", "0" * 64,
                "--build", pilot.BUILDS[0], "--require-p0"]
        errors = StringIO()
        with patch("sys.argv", args), redirect_stderr(errors), patch.object(pilot, "digest") as digest:
            with self.assertRaises(SystemExit) as exit_:
                pilot.main()
        self.assertEqual(exit_.exception.code, 2)
        self.assertIn("--build", errors.getvalue().splitlines()[-1])
        digest.assert_not_called()
