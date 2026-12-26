"""Small, offline checks for the #1437 pilot recipe and its evidence."""
from collections import Counter
import tempfile
from pathlib import Path
import unittest

import property_pilot as pilot


class PropertyPilotTests(unittest.TestCase):
    def test_catalog_presence_matrix(self):
        cases = list(pilot.catalog_presence())
        self.assertEqual(len(cases), len(set(cases)))
        self.assertEqual(Counter(c.operation for c in cases), {
            "new_cf": 17, "new_file": 17, "small_cf": 25, "full_file": 25, "partial_file": 25,
        })
        for operation in ("small_cf", "full_file", "partial_file"):
            for field, _, a, b in pilot.transitions():
                if field == pilot.CLIENT:
                    continue
                actual = {(c.old, c.new) for c in cases if c.operation == operation
                          and c.field == field and c.path == pilot.CATALOG}
                self.assertEqual(actual, {(a, b), (b, a), (a, None), (b, None), (a, ""), (b, "")})

    def test_selected_catalog_refusal_is_specific_to_files_and_diagnostic(self):
        from subprocess import CompletedProcess
        from unittest.mock import patch

        args = ("infobase", "config", "import", "files")
        result = CompletedProcess(args, 1, stderr=(
            b"[ERROR] selected Catalog descriptor compilation is not yet supported on this backend; nothing written"
        ))
        with patch.object(pilot.subprocess, "run", return_value=result):
            self.assertEqual(pilot.run("unused", None, *args, measure=True),
                             {"exit": 1, "code": "selected_catalog_unsupported"})
            with self.assertRaises(RuntimeError):
                pilot.run("unused", None, *args[:-1], measure=True)
            result.stderr += b"\n[REPORT] additional information"
            self.assertEqual(pilot.run("unused", None, *args, measure=True)["exit"], 1)
            result.stderr += b"\n[ERROR] unrelated failure"
            with self.assertRaises(RuntimeError):
                pilot.run("unused", None, *args, measure=True)

    def test_six_operations(self):
        cases = list(pilot.cases())
        self.assertEqual(len(set(cases)), 90)
        self.assertEqual(Counter(c.operation for c in cases), {
            "new_cf": 19, "small_cf": 25, "saved_cf": 11,
            "new_file": 19, "full_file": 12, "partial_file": 4,
        })

    def test_omissions_and_resets(self):
        for field, server, first, second in pilot.transitions():
            changes = {(c.old, c.new) for c in pilot.cases()
                       if (c.operation, c.field, c.server) == ("small_cf", field, server)
                       and c.old != c.new}
            self.assertEqual(changes, {(first, None), (second, None),
                                       (first, second), (second, first)})

    def test_incorrect_independent_value_is_detected(self):
        with tempfile.TemporaryDirectory() as work:
            tree = Path(work)
            pilot.small_tree(pilot.combined(pilot.BUILDS[0]) / "native", tree)
            case = pilot.Case("small_cf", "CheckUnique", "true", None)
            state = pilot.read(tree, case)
            with self.assertRaisesRegex(ValueError, "CheckUnique"):
                pilot.compare_reference(case, state, dict(state, value="false"))
            pilot.edit(tree, case)
            self.assertEqual(pilot.read(tree, case), dict(state, present=False, value=None))

    def test_explicit_reset_is_distinct_from_omission(self):
        for case in pilot.reset_probes():
            with tempfile.TemporaryDirectory() as work:
                tree = Path(work)
                pilot.small_tree(pilot.combined(pilot.BUILDS[0]) / "native", tree)
                pilot.edit(tree, case)
                observed = pilot.read(tree, case)
                self.assertTrue(observed["present"])
                self.assertEqual(observed["value"], "")

    def test_changed_export_after_refusal_is_detected(self):
        from unittest.mock import patch

        def simulate(binary, work, *args, measure=False):
            if measure:
                return {"exit": 255, "code": "file_error"}
            if "create" in args:
                (work / "db").mkdir()
                (work / "db/1Cv8.1CD").write_bytes(b"original")
            if "export" in args:
                tree = work / args[-1]
                tree.mkdir()
                (tree / "other.xml").write_text("lost" if args[-1] == "after" else "original")

        with tempfile.TemporaryDirectory() as directory, patch.object(pilot, "run", simulate):
            work = Path(directory)
            (work / "src").mkdir()
            (work / "src/other.xml").write_text("original")
            case = pilot.Case("full_file", "CheckUnique", "true", None)
            with self.assertRaisesRegex(ValueError, "changed after refused import"):
                pilot.measure_file("unused", work, pilot.BUILDS[0], case)

    def test_refused_cf_cannot_publish_output(self):
        from unittest.mock import patch

        def simulate(binary, work, *args, measure=False):
            (work / "out.cf").write_bytes(b"partial")
            return {"exit": 2, "code": "base_free_compile_failed"}

        with tempfile.TemporaryDirectory() as directory, patch.object(pilot, "run", simulate):
            case = pilot.Case("new_cf", "CheckUnique", None, None)
            with self.assertRaisesRegex(ValueError, "published after refusal"):
                pilot.measure_cf("unused", Path(directory), pilot.BUILDS[0], case, None)

    def test_bootstrap_must_preserve_previous_value_before_load(self):
        from unittest.mock import patch

        def simulate(binary, work, *args, measure=False):
            if "bootstrap" in args:
                (work / "base.cf").write_bytes(b"base")
            elif "export" in args:
                tree = work / args[3]
                tree.mkdir()
                (tree / "catalog.xml").write_text("<CodeLength>9</CodeLength>")
            else:
                self.fail("attempted load with a different previous value")

        with tempfile.TemporaryDirectory() as directory, patch.object(pilot, "run", simulate):
            work = Path(directory)
            (work / "src").mkdir()
            (work / "src/catalog.xml").write_text("<CodeLength>11</CodeLength>")
            case = pilot.Case("small_cf", "CodeLength", "11", None)
            with self.assertRaisesRegex(ValueError, "initial CF export differs"):
                pilot.measure_cf("unused", work, pilot.BUILDS[0], case, None)
