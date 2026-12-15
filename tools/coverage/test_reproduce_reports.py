"""Test the report runner, including refusal paths that must never publish output."""
from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch

import reproduce_reports as probes


class ReportOutcomes(unittest.TestCase):
    def classify(self, label, reason, *, exit_code=2, publish=None, extra=False, command=probes.EDT):
        def binary(args, *, cwd, **kwargs):
            if publish == "empty":
                (cwd / "out").mkdir()
            elif publish == "tree":
                (cwd / "out").mkdir()
                (cwd / "out" / "Configuration.xml").write_bytes(b"data")
            error = "base_free_compile_failed" if command == probes.BOOT else "conversion.edt-encode-preflight-failed"
            errors = [{"code": error, "message": reason}]
            if extra:
                errors.append({"code": "other", "message": "unrelated failure"})
            log = json.dumps({"errors": errors}).encode()
            return subprocess.CompletedProcess(args, exit_code, b"", log)

        with patch.object(probes.subprocess, "run", binary), redirect_stdout(io.StringIO()):
            status, _ = probes.run(Path("ibcmd-rs"), label, command, {})
            return status

    def test_partial_binding_cannot_be_accepted(self):
        cause = "EDT adopted CommonModule has no base UUID"
        self.assertEqual(self.classify("1121-no-base", cause), "rejected-control")
        for changes in ({"exit_code": 0, "publish": "tree"}, {"publish": "empty"},
                        {"exit_code": 1}, {"extra": True}):
            with self.subTest(changes=changes):
                self.assertEqual(self.classify("1121-no-base", cause, **changes), "unexpected")
        self.assertEqual(self.classify("1121-no-base", "missing module"), "unexpected")

    def test_missing_type_requires_primary_diagnostic(self):
        chart = ("  ChartOfCharacteristicTypes       1 object(s)  [BLOCKED: read error: CovTemplate: "
                 "predefined: <items> predefined node missing <type>. edt: ChartOfCharacteristicTypes: "
                 "13 source cell(s) not covered by any spec field (no passthrough/Raw allowed — §1.0) "
                 "— uncovered: [predefined/items/content]]\n")
        catalog = ("  Catalog                          1 object(s)  [BLOCKED: read error: Probe: "
                   "edt: envelope mismatch: missing <name> element]\n")
        supported = "  Configuration                    1 object(s)  [supported]"
        self.assertEqual(self.classify("1118-predefined", chart + supported), "rejected-control")
        self.assertEqual(self.classify("1118-predefined", catalog + chart + supported), "unexpected")
        self.assertEqual(self.classify("1118-predefined", "uncovered: [predefined/items/content]"),
                         "unexpected")

    def test_keep_fixtures_preserves_only_explicit_debug_trials(self):
        result = subprocess.CompletedProcess([], 2, b"", b"{}")
        with tempfile.TemporaryDirectory() as parent, patch.object(tempfile, "tempdir", parent):
            for value in (None, "0", "1"):
                with self.subTest(value=value), patch.dict(os.environ):
                    if value is None:
                        os.environ.pop("IBCMD_TEST_KEEP_FIXTURES", None)
                    else:
                        os.environ["IBCMD_TEST_KEEP_FIXTURES"] = value
                    log = io.StringIO()
                    with patch.object(probes.subprocess, "run", return_value=result), redirect_stdout(log):
                        probes.run(Path("ibcmd-rs"), "control", probes.EDT, {"sample.mdo": b"data"})
                    row = json.loads(log.getvalue())
                    if value == "1":
                        self.assertNotIn("removed", row)
                        self.assertEqual((Path(row["kept"]) / "src/sample.mdo").read_bytes(), b"data")
                    else:
                        self.assertNotIn("kept", row)
                        self.assertFalse(Path(row["removed"]).exists())

    def test_missing_table_and_missing_column_are_distinct(self):
        header = "1 rows of the tree cannot be compiled without a base:\n"
        form = "CommonForms/CovProbe.xml kind body id: the native form writer refuses it: "
        cause = header + form + "a choice parameter link names Items.Rows.CurrentData.Owner, which the writer cannot place"
        self.assertEqual(self.classify("1110-link", cause, command=probes.BOOT), "rejected-control")
        cause = header + form + "<Save> names Object.Period, which the writer cannot place"
        self.assertEqual(self.classify("1117-save", cause, command=probes.BOOT), "rejected-incomplete")
        combined = cause.replace(header, header.replace("1 rows", "2 rows") + "Catalogs/Test.xml: no <Indexing>\n")
        self.assertEqual(self.classify("1117-save", combined, command=probes.BOOT), "unexpected")
        self.assertEqual(self.classify("1117-save", cause.replace("Period", "Other"), command=probes.BOOT),
                         "unexpected")

    def test_rebuild_uses_export_but_checks_against_original_form(self):
        form = probes.trials.FORM
        source = {form: b"original"}
        exported = {form: b"first export"}
        calls = []

        def check(label, command, payload, **options):
            calls.append((payload, options.get("expected_form")))
            return [b"first.cf", exported, b"second.cf", exported][len(calls) - 1]

        probes.check_bindings(check, [("example", source)], "8.3.27", repeat=True)
        self.assertEqual(calls, [(source, None), (b"first.cf", b"original"),
                                 (exported, None), (b"second.cf", b"original")])

    def test_failed_export_is_not_reused_as_an_input(self):
        source = {probes.trials.FORM: b"original"}
        check = Mock(side_effect=[b"first.cf", None])
        probes.check_bindings(check, [("example", source)], "8.5.1", repeat=True)
        self.assertEqual(check.call_count, 2)

    def test_fresh_suite_requires_all_controls_on_each_profile(self):
        with patch.object(probes.trials, "fresh_form_cases", return_value=()):
            with self.assertRaisesRegex(RuntimeError, "incomplete fresh form"):
                probes.check_fresh_forms(self.fail)

    def test_owner_suite_requires_both_owners_and_both_id_cases(self):
        with patch.object(probes.trials, "form_owner_cases", return_value=()):
            with self.assertRaisesRegex(RuntimeError, "owner"):
                probes.check_form_owners(self.fail, "8.3.27.2214", "8.3.27")


if __name__ == "__main__":
    unittest.main()
