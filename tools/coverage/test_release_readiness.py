import hashlib
import io
import json
from contextlib import redirect_stderr, redirect_stdout
from copy import deepcopy
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import release_readiness as readiness


EXAMPLE = Path(__file__).parent / "examples" / "readiness"


class Readiness(unittest.TestCase):
    def setUp(self):
        self.plan = json.loads((EXAMPLE / "plan.json").read_bytes())
        self.run = json.loads((EXAMPLE / "run.json").read_bytes())
        self.db = self.run["results"][1]

    def render(self, code, *runs):
        out = io.StringIO()
        actual = readiness.render(self.plan, runs, EXAMPLE.resolve(), out)
        self.assertEqual(actual, code, out.getvalue())
        return out.getvalue()

    def test_complete_example_and_duplicate(self):
        args = [str(EXAMPLE / x) for x in ("plan.json", "run.json")]
        with redirect_stdout(io.StringIO()) as out:
            self.assertEqual(readiness.main(args), 0)
        report = out.getvalue()
        self.assertIn("Подтверждено 2/2", report)
        self.assertIn("[exact](database.md)", report)
        self.assertEqual(report, self.render(0, self.run, self.run))

    def test_missing_or_skipped_application(self):
        self.assertIn("Осталось 2", self.render(1))
        self.assertIn("Осталось 2", self.render(1, dict(self.run, results=[])))
        self.db.update(outcome="skipped", reason="no lab")
        self.assertIn("skipped", self.render(1, self.run))
        self.run["results"].pop()
        report = self.render(1, self.run)
        self.assertIn("unconfirmed", report)
        self.assertIn("Осталось 1", report)

    def test_control_and_stale_corpus_are_not_candidate_results(self):
        for key in ("candidate", "fixtures"):
            old = dict(self.run, **{key: "c" * 40})
            self.assertIn("Осталось 2", self.render(1, old))
            self.assertIn("Вне зачёта", self.render(0, old, self.run))

    def test_retry_cannot_hide_failure(self):
        failed = deepcopy(self.run)
        failed["results"][1].update(outcome="failed", reason="missing | object")
        report = self.render(1, failed, self.run)
        self.assertEqual(report, self.render(1, self.run, failed))
        self.assertIn("missing &#124; object", report)
        self.assertIn("[exact](database.md)", report)
        self.assertIn("Осталось 1", report)

    def test_equivalence_and_refusal_need_justification_and_matching_expectations(self):
        self.db.update(outcome="equivalent")
        with self.assertRaisesRegex(ValueError, "reason"):
            self.render(0, self.run)
        self.db["reason"] = "documented equivalence"
        self.assertIn("equivalent", self.render(0, self.run))
        self.db.update(outcome="expected_refusal", reason="incompatible profile")
        self.render(1, self.run)
        self.plan["checks"][1]["expect"] = "refusal"
        self.render(0, self.run)
        self.db.update(outcome="exact")
        self.render(1, self.run)

    def test_excluded_only_by_the_plan_with_reason(self):
        self.run["results"].pop()
        self.plan["checks"][1]["not_applicable"] = " "
        with self.assertRaisesRegex(ValueError, "not_applicable"):
            self.render(0, self.run)
        self.plan["checks"][1]["not_applicable"] = "offline-only package"
        self.assertIn("1/1", self.render(0, self.run))
        self.plan["checks"].pop(0)
        with self.assertRaisesRegex(ValueError, "no required"):
            self.render(0)

    def test_empty_and_duplicate_scope(self):
        self.plan["checks"] *= 2
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.render(0, self.run)
        self.plan["checks"].clear()
        with self.assertRaisesRegex(ValueError, "no required"):
            self.render(0)

    def test_offline_evidence_is_not_a_database_result(self):
        self.db.update(evidence="report.json")
        with self.assertRaisesRegex(ValueError, "offline totals"):
            self.render(0, self.run)
        self.db.update(report="report.json")
        with self.assertRaisesRegex(ValueError, "separate check"):
            self.render(0, self.run)
        self.plan["checks"][0]["backend"] = "SQL Server"
        with self.assertRaisesRegex(ValueError, "offline"):
            self.render(0, self.run)

    def test_offline_report_with_arbitrary_filename_is_not_database_evidence(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            report = root / "round-trip.log"
            report.write_bytes((EXAMPLE / "report.json").read_bytes())
            self.run["results"][0]["report"] = report.name
            self.db["evidence"] = report.name
            with self.assertRaisesRegex(ValueError, "offline totals"):
                readiness.render(self.plan, [self.run], root, io.StringIO())
        self.assertFalse(root.exists())

    def test_unknown_or_missing_evidence(self):
        self.db["evidence"] = "missing.md"
        with self.assertRaisesRegex(ValueError, "existing evidence"):
            self.render(0, self.run)
        self.db["id"] = "unexpected"
        with self.assertRaisesRegex(ValueError, "unexpected check"):
            self.render(0, self.run)

    def test_invalid_input_never_emits_a_ready_table(self):
        with redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
            self.assertEqual(readiness.main([str(EXAMPLE / "report.json")]), 2)
        self.assertFalse(out.getvalue())

    def test_incomplete_changed_or_regressing_round_trip(self):
        report = json.loads((EXAMPLE / "report.json").read_bytes())
        lines = report["summary"]
        with TemporaryDirectory() as folder:
            path = Path(folder) / "report.json"
            for changes, expected in [
                ({"regressions": ["missing object"]}, "failed"),
                ({"known": ["gap"]}, "failed"),
                ({"summary": []}, "unconfirmed"),
                ({"summary": [lines[0]] * 2}, "unconfirmed"),
                ({"summary": [lines[0], lines[1].replace("equal 2", "equal 1")]}, "failed"),
            ]:
                raw = json.dumps(dict(report, **changes)).encode()
                path.write_bytes(raw)
                result = readiness.round_trip(path, hashlib.sha256(raw).hexdigest())
                self.assertEqual(result[0], expected)
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                readiness.round_trip(path, "0" * 64)
            path.write_bytes(b"{}")
            with self.assertRaisesRegex(ValueError, "section"):
                readiness.round_trip(path, hashlib.sha256(b"{}").hexdigest())
