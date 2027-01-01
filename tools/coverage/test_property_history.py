"""Reconstructed owner controls for the three saved coverage profiles."""
from hashlib import sha256
from tempfile import TemporaryDirectory
from pathlib import Path
from unittest import TestCase

import property_map as pm


class HistoryTests(TestCase):
    def test_pinned_inventory(self):
        expanded = pm.inventory()
        index = pm.historical_inventory(expanded)
        self.assertEqual(len(expanded), 163)
        self.assertEqual(len(index), 146)
        self.assertEqual(len(index.keys() - pm.PILOT), 141)
        item = index["Subsystem", "IncludeHelpInContents"]
        self.assertEqual((item["line"], item["conditions"]), ("57925|57952", "57907|57933"))
        # Sorted top-level owner paths from combined/native at CONTROL_LINK.
        # A replacement in the same class would preserve the read count.
        owners = {
            "8.3.27.2214": "5a93483302033d78123eb8d04756e1d80aba891ef5a6324b57f8c23b77848453",
            "8.5.1.1150": "8fc50cba50eeca1e9e5800b00cbf2c9d4ad6434117b7222215306434b5de07e3",
            "8.5.1.1529": "ea9b825fbadbccf447ea933c90fb5b80ba1c2f47814f56bf5d298dd293fa2809",
        }
        for build, total in zip(pm.pilot.BUILDS, (4243, 4291, 4833), strict=True):
            fields = pm.controls(build, index)
            self.assertEqual(sum(map(len, fields.values())), total)
            paths = {path for values in fields.values() for path in values}
            self.assertEqual(sha256("\n".join(sorted(paths)).encode()).hexdigest(), owners[build])
            values = fields[pm.TASK]
            self.assertEqual(len(values), 17)
            cases = list(pm.edit_cases(index[pm.TASK], values))
            self.assertEqual([(case.old, case.new) for _, case in cases],
                             [("Task.CovTask", "Task.CovAddressedTask"), ("Task.CovTask", None)])

    def test_table_event_forms_only_extend_current_controls(self):
        index = pm.inventory()
        key = ("CommonForm", "UseStandardCommands")
        current = pm.controls("8.5.1.1529", index)[key]
        historical = pm.controls("8.5.1.1529", pm.historical_inventory(index))[key]
        self.assertEqual(current.keys() - historical.keys(), {
            "CommonForms/CovTableEventTemplate.xml",
            "CommonForms/CovUnboundTableEvents.xml",
        })
        self.assertEqual(historical, {path: current[path] for path in historical})

    def test_missing_reference(self):
        index = pm.historical_inventory(pm.inventory())
        del index["BusinessProcess", "Task"]
        with self.assertRaisesRegex(ValueError, "Task"):
            pm.controls(pm.pilot.BUILDS[0], index)

    def test_equal_totals_do_not_hide_another_identity(self):
        expanded = pm.inventory()
        expanded["Catalog", "EditType"]["field_id"] = "Catalog.Other"
        with self.assertRaisesRegex(ValueError, "annotations"):
            pm.historical_inventory(expanded)

    def test_wrong_target_uuid_despite_matching_export(self):
        index = pm.historical_inventory(pm.inventory())
        build = pm.pilot.BUILDS[0]
        values = pm.controls(build, index)[pm.TASK]
        native = pm.pilot.combined(build) / "native"
        records = {row["uuid"]: dict(revision="30", fields={
            "Task": dict(id="BusinessProcess.Task", value=row["target_uuid"])})
            for row in values.values()}
        with TemporaryDirectory() as work:
            for path in [*values, "Tasks/CovTask.xml", "Tasks/CovAddressedTask.xml"]:
                dest = Path(work) / "src" / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes((native / path).read_bytes())
            path = next(p for p in values if p not in (pm.ADDRESSED, "BusinessProcesses/CovTemplate.xml"))
            records[values[path]["uuid"]]["fields"]["Task"]["value"] = values[pm.ADDRESSED]["target_uuid"]
            rows = pm.read_rows(Path(work), index, {pm.TASK: values}, records)
            self.assertEqual([(r["requested_file"], r["first_difference"]) for r in rows
                              if r["result"] != "exact"], [(path, "stored_slot")])

    def test_ambiguous_task_name(self):
        target = pm.pilot.combined(pm.pilot.BUILDS[0]) / "native/Tasks/CovTask.xml"
        with self.assertRaisesRegex(ValueError, "ambiguous task"):
            pm.bind_tasks([target, target], {})

    def test_replacement_and_omission_in_owner_xml(self):
        root = pm.pilot.combined(pm.pilot.BUILDS[0]) / "native"
        original = (root / "BusinessProcesses/CovTemplate.xml").read_bytes()
        with TemporaryDirectory() as work:
            for path in ("Tasks/CovAddressedTask.xml", "BusinessProcesses/CovTemplate.xml"):
                dest = Path(work) / path
                dest.parent.mkdir()
                dest.write_bytes((root / path).read_bytes())
            task = Path(work) / "Tasks/CovAddressedTask.xml"
            target = pm.properties(task, "Task")[1]
            for new in ("Task.CovAddressedTask", None):
                dest.write_bytes(pm.change_owner(original, "Task", "Task.CovTask", new))
                actual = pm.observation(dest, *pm.TASK)
                self.assertEqual(actual["present"], new is not None)
                self.assertEqual(actual["value"], new)
                self.assertEqual(actual.get("target_uuid"), target if new else None)
