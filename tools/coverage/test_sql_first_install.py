"""Offline checks for the opt-in lab. These do not count as live activation."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check_sql_first_install as lab


class InstallationChecks(unittest.TestCase):
    def test_registration_must_be_unique(self):
        value = "11111111-1111-4111-8111-111111111111"
        line = f"cluster : {value}\r\n"
        self.assertEqual(value, lab.identifier(line, "cluster"))
        for invalid in ("", line + line, line.replace("1", "0").replace("4", "0").replace("8", "0")):
            with self.assertRaises(ValueError):
                lab.identifier(invalid, "cluster")

    def test_refusal_cannot_leave_stage_or_registration(self):
        empty = dict.fromkeys(lab.TABLES, 0)
        empty["Config"] = 11
        lab.retained_state(empty, empty.copy())
        for table in lab.TABLES:
            changed = {**empty, table: empty[table]+1}
            with self.assertRaises(ValueError):
                lab.retained_state(empty, changed)
            if table != "Config":
                with self.assertRaises(ValueError):
                    lab.retained_state(changed, changed)

    def test_2214_requires_confirmed_services_only_after_activation(self):
        active = dict.fromkeys(lab.TABLES, 0)
        active.update(Config=11, ConfigCAS=52, _ExtensionsInfo=1, _ExtensionsRestruct=5)
        lab.require_active_counts(active, "8.3.27.2214")
        for table, bad_count in (("_ExtensionsRestruct", 0), ("_ExtensionsRestruct", 6),
                                 ("_ExtensionsRestructNGS", 1), ("_ExtensionsInfoNGS", 1),
                                 ("ConfigCASSave", 1), ("_ExtensionsInfo", 2)):
            with self.subTest(table=table, count=bad_count), self.assertRaises(ValueError):
                lab.require_active_counts({**active, table: bad_count}, "8.3.27.2214")
        with self.assertRaises(ValueError):
            lab.require_active_counts(active, "8.5.1.1150")

    def test_never_drop_an_existing_or_replaced_database(self):
        for responses in ([ValueError("collision")], ["", "a"*64, "b"*64]):
            with patch.object(lab, "sql", side_effect=responses) as sql:
                with self.assertRaises(ValueError):
                    with lab.database({}):
                        pass
                self.assertFalse(any("DROP DATABASE" in c.args[0] for c in sql.call_args_list))

    def test_drop_owned_database_even_when_run_fails(self):
        row = {}
        with patch.object(lab, "sql", side_effect=["", "a"*64, "a"*64, "", "0"]) as sql:
            with self.assertRaisesRegex(ValueError, "failed"):
                with lab.database(row) as db:
                    raise ValueError("failed")
            self.assertTrue(row["database_removed"])
            self.assertEqual(sql.call_args_list[3].args[0], f"DROP DATABASE [{db}]")

    def test_session_requires_real_ids(self):
        result = lab.sp.CompletedProcess([], 0, stdout=json.dumps({"catalog": "", "document": ""}))
        with patch.object(lab, "command", return_value=result):
            with self.assertRaises(ValueError):
                lab.session("seed", 10001, "unused", lab.BUILDS[0])

    def test_inventory_preserves_paths_and_bytes(self):
        with tempfile.TemporaryDirectory() as path:
            root = Path(path)
            (root/"ConfigDumpInfo.xml").write_bytes(b"generated")
            item = root/"a.xml"
            item.write_bytes(b"a")
            old = lab.inventory(root)
            self.assertEqual(list(old), ["a.xml"])
            item.write_bytes(b"b")
            self.assertNotEqual(old, lab.inventory(root))
            item.write_bytes(b"a")
            item.rename(root/"b.xml")
            self.assertNotEqual(old, lab.inventory(root))
