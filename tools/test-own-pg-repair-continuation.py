"""Read-only regression proof for the repair runner's evidence and custody."""

import importlib.util
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    "repair_cli", Path(__file__).with_name("own-pg-repair-continuation.py")
)
REPLAY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(REPLAY)


def row(name, oid):
    return {"relname": name, "oid": oid, "relkind": "r",
            "relpersistence": "p", "relfilenode": oid}


class RepairCensusTests(unittest.TestCase):
    def test_exact_pending_removals_and_surviving_identities(self):
        before = {"relations": [row("core", 1), row("pendingng", 2)]}
        after = {"relations": [row("core", 1)]}
        good = REPLAY.repair_relation_facts(before, after, ["pendingng"])
        self.assertTrue(good["exact_removal_set"])
        self.assertTrue(good["surviving_relation_ids_exact"])
        self.assertTrue(good["no_added_relations"])
        self.assertFalse(REPLAY.repair_relation_facts(before, after, [])["exact_removal_set"])
        changed = {"relations": [row("core", 3)]}
        self.assertFalse(REPLAY.repair_relation_facts(
            before, changed, ["pendingng"])["surviving_relation_ids_exact"])
        added = {"relations": [row("core", 1), row("unrelated", 3)]}
        self.assertFalse(REPLAY.repair_relation_facts(
            before, added, ["pendingng"])["no_added_relations"])
        duplicate = {"relations": [row("core", 1), row("core", 2)]}
        with self.assertRaisesRegex(RuntimeError, "duplicate physical relation"):
            REPLAY.repair_relation_facts(before, duplicate, ["pendingng"])

    def test_all_eight_sealed_oracles_identify_the_known_removals(self):
        if not REPLAY.LAB.is_dir():
            self.skipTest("sealed local SQL evidence is unavailable")
        expected_counts = {"mixed-structure": 0, "mixed-commit": 3,
                           "seeded-data": 2, "seeded-commit": 2}
        for profile in REPLAY.PROFILES:
            for case, count in expected_counts.items():
                with self.subTest(profile=profile, case=case):
                    plan = REPLAY.frozen(profile, case)
                    self.assertEqual(len(plan["expected_removals"]), count)
                    start, end, _ = map(REPLAY.load, plan["snapshots"].values())
                    old = REPLAY.relation_map(start)
                    # The oracle used independent restored DBs. Simulate only
                    # the permitted within-database preservation of survivors.
                    projected_end = {**end, "relations": [
                        old[item["relname"]] for item in end["relations"]
                    ]}
                    facts = REPLAY.repair_relation_facts(start, projected_end,
                                                         plan["expected_removals"])
                    self.assertTrue(facts["exact_removal_set"])
                    self.assertTrue(facts["no_added_relations"])
                    self.assertTrue(facts["surviving_relation_ids_exact"])


class CustodyTests(unittest.TestCase):
    def test_creation_binds_oid_only_after_acknowledged_create(self):
        case = object.__new__(REPLAY.Case)
        case.own_db = SimpleNamespace(created=False, name="ibcmd817_registry_aabbccdd")
        case.prepared, case.create_attempted = True, False
        case.run = Mock()
        case.case_identity = object()
        case.peak = 10
        case.database_oid = None
        case.receipt = {"owned_targets": {"candidate": {}}}
        case.record = Mock()
        case.bind_pg = Mock()
        case.custody = Mock()
        case.pg = Mock(side_effect=["0", "ambiguous"])
        with patch.object(REPLAY.OWN, "path_identity", return_value=case.case_identity), \
                patch.object(REPLAY.shutil, "disk_usage",
                             return_value=SimpleNamespace(free=REPLAY.SQL.RESERVE + case.peak)):
            with self.assertRaisesRegex(RuntimeError, "creation OID not acknowledged"):
                case.create(case.own_db)
        self.assertTrue(case.create_attempted)
        self.assertIsNone(case.database_oid)
        self.assertFalse(case.own_db.created)
        case.custody.assert_not_called()

    def test_peak_guard_precedes_any_database_request(self):
        case = object.__new__(REPLAY.Case)
        case.own_db = SimpleNamespace(created=False, name="ibcmd817_registry_aabbccdd")
        case.prepared, case.create_attempted = True, False
        case.run = Mock()
        case.case_identity = object()
        case.peak = 10
        case.bind_pg = Mock()
        with patch.object(REPLAY.OWN, "path_identity", return_value=case.case_identity), \
                patch.object(REPLAY.shutil, "disk_usage",
                             return_value=SimpleNamespace(free=REPLAY.SQL.RESERVE + case.peak - 1)):
            with self.assertRaisesRegex(RuntimeError, "reserve plus peak"):
                case.create(case.own_db)
        case.bind_pg.assert_not_called()
        self.assertFalse(case.create_attempted)

    def test_cleanup_never_adopts_unproven_database_oid(self):
        case = object.__new__(REPLAY.Case)
        case.own_db = SimpleNamespace(created=True, name="ibcmd817_registry_aabbccdd")
        case.database_oid = None
        case.pg = Mock()
        with patch.object(REPLAY.OWN.OwnCase, "custody") as inherited:
            with self.assertRaisesRegex(RuntimeError, "no custody adoption"):
                case.custody("cleanup", case.own_db, cleanup=True)
            inherited.assert_not_called()
            case.pg.assert_not_called()
        case.database_oid = "100"
        case.pg.return_value = "101"
        with patch.object(REPLAY.OWN.OwnCase, "custody"):
            with self.assertRaisesRegex(RuntimeError, "database was replaced"):
                case.custody("cleanup", case.own_db, cleanup=True)
        self.assertEqual(case.database_oid, "100")

    def test_partial_cleanup_refuses_ambiguous_path(self):
        case = object.__new__(REPLAY.Case)
        case.run = Mock()
        case.run.exists.return_value = True
        case.run.is_symlink.return_value = False
        case.own_db = SimpleNamespace(name="ibcmd817_registry_aabbccdd")
        case.case_identity = None
        case.prepared = case.create_attempted = False
        records = []
        with patch.object(REPLAY.shutil, "disk_usage",
                          return_value=SimpleNamespace(free=1234)), \
                patch.object(REPLAY.OWN, "remove_verified_scratch") as remove:
            self.assertFalse(case.cleanup_partial(lambda receipt: records.append(dict(receipt))))
            remove.assert_not_called()
        self.assertEqual(records[-1]["status"], "retained_blocked")
        self.assertEqual(records[-1]["free_after_cleanup"], 1234)


if __name__ == "__main__":
    unittest.main()
