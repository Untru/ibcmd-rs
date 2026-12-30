"""Offline tests for the supplementary managed form measurements."""

import sys
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import form_oracle_rest as rest


class PlanTests(unittest.TestCase):
    def test_partition(self):
        plan = rest.inventory()
        counts = Counter(row["group"] for row in plan.values())
        self.assertEqual(sum(counts.values()), 919)
        self.assertEqual(counts, {"phase0": 593, "A": 65, "B": 59, "C": 202})
        self.assertEqual(sum(r["account"] == "transient" for r in plan.values()), 26)
        self.assertTrue(all(r.get("reason") == "stage 2" for r in plan.values()
                            if r["account"] == "not_probed"))
        self.assertEqual(plan["DynamicListExtInfo.queryText"]["account"], "not_probed")
        self.assertEqual(plan["Form.baseForm"]["reason"], "stage 2")
        self.assertEqual(plan["Form.interfaceType"]["account"], "supplement")

    def test_shared_hosts(self):
        plan = rest.inventory()
        hosts = {"Form", *(h for h, _, _ in rest.fo.CONTROL_KIND_TEMPLATES)}
        for key in ("Visible.visible", "Titled.title", "FormField.readOnly",
                    "FormGroup.type", "DataItem.dataPath", "Decoration.shortcut"):
            self.assertEqual(set(plan[key]["hosts"]), hosts)


class DiffTests(unittest.TestCase):
    def test_middle_and_ambiguous(self):
        changes = rest.diff(["a", "b", "c"], ["a", "x", "y", "b", "c"])
        self.assertEqual([d["probe"] for d in changes], ["5", "x", "y"])
        self.assertEqual(changes[0]["inserted"], [[1, 3]])
        with self.assertRaises(rest.Uncertain):
            rest.diff(["a"], ["a", "a"])

    def test_full_diff_and_guid(self):
        before = ["aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"] * 40
        after = ["bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"] * 40
        changes = rest.diff(before, after)
        self.assertEqual(len(changes), 40)
        self.assertEqual(changes[-1]["probe"], after[-1])

    def test_identity(self):
        name = rest.fo.BraceString("ProbeTarget")
        wanted = [["87", "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"], *(["z"] * 20), name]
        tree = [[name], ["88", name], wanted]
        self.assertIs(rest.locate(tree, "InputField", "87"), wanted)
        with self.assertRaises(rest.Uncertain):
            rest.locate(tree + [wanted], "InputField", "87")


import tempfile
from unittest.mock import Mock


class CollectionTests(unittest.TestCase):
    def test_rejection_and_resume(self):
        def case(key):
            xml = rest.fo.wrap_form_xml("2.22")
            return rest.Case(key, "Form", "int", "Size", "7", "<Size>7</Size>",
                             xml, rest.fo.wrap_form_xml("2.22", "<Size>7</Size>"))

        cases = list(map(case, ("A.first", "B.second", "C.third")))
        session = Mock()
        output = {"raw_body": "{rev,{bag}}", "exported_xml": "<Form/>"}

        def batch(forms):
            if cases[-1].name in forms:
                raise InterruptedError()
            bad = {n: "invalid Size" for n, xml in forms.items()
                   if n == cases[0].name and "<Size>" in xml}
            return {n: output for n in forms if n not in bad}, bad

        session.run_batch.side_effect = batch
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            with self.assertRaises(InterruptedError):
                rest.collect(session, cases, path, 2)
            session.run_batch.reset_mock()
            session.run_batch.side_effect = lambda forms: ({n: output for n in forms}, {})
            rows = rest.collect(session, cases, path, 2)
            self.assertEqual([r["status"] for r in rows],
                             ["refused", "no_storage_change", "no_storage_change"])
            self.assertEqual(session.run_batch.call_count, 2)
            for call in session.run_batch.call_args_list:
                self.assertEqual(list(call.args[0]), [cases[-1].name])

    def test_unmarked_work(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "foreign").touch()
            with self.assertRaises(ValueError):
                rest.prepare(path, 0)
            self.assertEqual([p.name for p in path.iterdir()], ["foreign"])
