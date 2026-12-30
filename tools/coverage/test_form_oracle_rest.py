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
