"""Offline checks for the historical keys and their public schema annotations."""
from unittest import TestCase

import historical_controls as hc
import property_map as pm


class HistoricalControlsTests(TestCase):
    def setUp(self):
        self.history = hc.historical()
        self.current = pm.inventory()

    def test_reconciliation_by_key(self):
        report = hc.compare(dict(reversed(self.history.items())), self.current)
        self.assertEqual(report["historical"], 146)
        self.assertEqual(report["current"], 163)
        self.assertEqual(report["shared"], 145)
        self.assertEqual(report["shared_by_context"], {"owner": 144, "wrapper.commands": 1})
        self.assertEqual(report["historical_only_reference"], "BusinessProcess.Task")
        both = {"ExecuteAfterWriteDataHistoryVersionProcessing", "IncludeHelpInContents",
                "UpdateDataHistoryImmediatelyAfterWrite", "UseStandardCommands"}
        additions = {
            "ExchangePlan": both | {"CodeLength", "DescriptionLength", "DistributedInfoBase", "QuickChoice"},
            "InformationRegister": both | {"DataLockControlMode", "EditType", "EnableTotalsSliceFirst",
                                           "EnableTotalsSliceLast", "FullTextSearch",
                                           "InformationRegisterPeriodicity"},
        }
        expected = sorted(f"{owner}.{field}" for owner, fields in additions.items() for field in fields)
        self.assertEqual(report["current_only"], expected)

    def test_same_counts_do_not_hide_a_replaced_key(self):
        row = self.history.pop(("Task", "CheckUnique"))
        self.history["Task", "CodeLength"] = dict(row, field="CodeLength", field_id="Task.CodeLength")
        with self.assertRaisesRegex(ValueError, "CodeLength"):
            hc.compare(self.history, self.current)

    def test_reference_is_outside_scalar_controls(self):
        self.current[hc.REFERENCE] = self.history[hc.REFERENCE]
        with self.assertRaisesRegex(ValueError, "historical control"):
            hc.compare(self.history, self.current)

    def test_inherited_identity_and_wrapper_context(self):
        for key, attr, value in [
            (("Catalog", "IncludeHelpInContents"), "field_id", "Catalog.IncludeHelpInContents"),
            (hc.WRAPPER, "context", "owner"),
            (hc.HELP, "field_id", "BasicDbObject.IncludeHelpInContents"),
        ]:
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "FieldId or context"):
                hc.compare(self.history, {**self.current, key: dict(self.current[key], **{attr: value})})

    def test_subsystem_guards_stay_paired_with_their_nodes(self):
        self.history[hc.HELP]["conditions"] = "57933|57907"
        with self.assertRaisesRegex(ValueError, "Subsystem"):
            hc.compare(self.history, self.current)
        self.current[hc.HELP]["conditions"] = "57907"
        with self.assertRaisesRegex(ValueError, "MetaTree"):
            hc.compare(hc.historical(), self.current)

    def test_nested_guard_chain_is_ordered(self):
        self.current["Task", "NumberAllowedLength"]["conditions"] = "55665,55661"
        with self.assertRaisesRegex(ValueError, "MetaTree"):
            hc.compare(self.history, self.current)
