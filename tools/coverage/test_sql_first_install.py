"""Offline checks for the opt-in lab. These do not count as live activation."""
from contextlib import nullcontext
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check_sql_first_install as lab


class InstallationChecks(unittest.TestCase):
    def setUp(self):
        counts = dict.fromkeys(lab.TABLES, 0)
        counts["Config"] = 11
        self.control = {"main": "11111111-1111-4111-8111-111111111111"}
        self.clean = dict(counts=counts, config_sha256="a"*64, data_sha256=lab.fingerprint(self.control),
                          generation_sha256=lab.sha256(b"1"*40).hexdigest())

    def refused_attempt(self, route, failed, after_import, last=None, *,
                        truncated_error=b"stream range is out of bounds: address 0, length 16, stream length 8"):
        build = "8.3.27.2214"
        row = self.row = dict(build=build, route=route, commands=[], status="blocked")
        last = self.control if last is None else last
        state = self.clean

        def command(args, **kwargs):
            nonlocal state
            step = row["step"]
            if step in ("import", "load"):
                state = after_import
            elif step == "first_apply":
                state = self.clean
            refused = step in ("truncated", failed)
            output = b"1"*40 if "generation-id" in args else b""
            error = b""
            if step == "truncated":
                error = truncated_error
            elif step == failed:
                error = (b'configuration extension "CovCombined" was not found' if step == "import"
                         else b"named extension is not in the existing registry")
            return lab.sp.CompletedProcess(args, int(refused), stdout=output, stderr=error)

        with (tempfile.TemporaryDirectory() as path,
              patch.object(lab, "database", return_value=nullcontext("unused")),
              patch.object(lab, "cluster", return_value=nullcontext(([], 10001))),
              patch.object(lab, "session", side_effect=[self.control, self.control, last]) as sessions,
              patch.object(lab, "command", command),
              patch.object(lab, "snapshot", lambda db: state["counts"]),
              patch.object(lab, "sql", return_value="A"*64)):
            work = Path(path)
            for tool in ("ragent", "ras", "rac"):
                (work/f"{tool}.exe").touch()
            (work/"before.cfe").write_bytes(b"synthetic")
            (work/"create.json").write_text(json.dumps({
                "ok": True, "apply": {"executed": True, "platform_profile": "platform-"+build}}))
            for tree in ("base", "main"):
                (work/tree).mkdir()
                (work/tree/"Configuration.xml").write_text('<root><main uuid="test"/></root>')
            lab.attempt("unused", build, work, route, work, work, row)
        self.assertEqual(row["status"], "refused")
        self.assertIn("phases", row)
        self.assertEqual([c.args[0] for c in sessions.call_args_list],
                         ["seed_main", "verify_main", "verify_main"])
        self.assertEqual(row["after_truncated_state"], self.clean)
        self.assertIs(row["install_evidence"]["generation_changed"], False)
        self.assertIs(row["install_evidence"]["fresh_session"], False)
        return row

    def test_truncated_control_requires_archive_read_error(self):
        row = self.refused_attempt("cfe", "load", self.clean)
        control, = (c for c in row["commands"] if c["step"] == "truncated")
        self.assertEqual(control["reason"], "truncated_input")
        self.assertEqual(row["truncated_control"], "confirmed")
        self.assertEqual(row["refusal"], "not_registered")

    def test_registry_refusal_leaves_truncated_control_unconfirmed(self):
        row = self.refused_attempt("xml", "import", self.clean,
                                   truncated_error=b"named extension is not in the existing registry")
        control, = (c for c in row["commands"] if c["step"] == "truncated")
        self.assertEqual(control["reason"], "not_registered")
        self.assertEqual(row["truncated_control"], "unconfirmed")
        self.assertEqual(row["refusal"], "extension_not_found")
        self.assertEqual(row["install_evidence"]["status"], "refused_before_apply")
        self.assertEqual(row["phases"], dict(before_import=self.clean, after_import=self.clean))

    def test_unverified_corrupt_input_cannot_pass_the_run(self):
        row = dict(status="passed", database_removed=True, scratch_removed=True, unregistered=True)
        self.assertFalse(lab.run_passed(row))
        self.assertFalse(lab.run_passed(dict(row, truncated_control="unconfirmed")))
        self.assertTrue(lab.run_passed(dict(row, truncated_control="confirmed")))

    def test_load_refusal_has_no_apply_phase(self):
        row = self.refused_attempt("cfe", "load", self.clean)
        self.assertNotIn("first_apply", [c["step"] for c in row["commands"]])
        self.assertEqual(row["phases"], dict(before_import=self.clean, after_import=self.clean))
        self.assertEqual(row["install_evidence"]["status"], "refused_before_apply")

    def test_import_stage_is_observed_before_apply_refusal(self):
        pending = dict(self.clean["counts"], ConfigCASSave=3, _ExtensionsInfoNGS=1)
        staged = dict(self.clean, counts=pending, data_sha256=None)
        row = self.refused_attempt("xml", "first_apply", staged)
        self.assertEqual(row["phases"], dict(before_import=self.clean, after_import=staged,
                                             after_apply=self.clean))
        self.assertEqual(row["install_evidence"]["status"], "refused_at_apply")
        del row["phases"]["after_import"]
        self.assertEqual(lab.install_evidence(row)["status"], "unconfirmed")

    def test_installation_needs_fresh_session_after_apply(self):
        active = dict(self.clean, counts=dict(self.clean["counts"], ConfigCAS=3, _ExtensionsInfo=1))
        row = dict(route="cfe", build="8.3.27.2214", inputs={"before_sha256": "f"*64},
                   commands=[dict(step="load", exit=0), dict(step="first_apply", exit=0)],
                   phases=dict(before_import=self.clean, after_import=dict(self.clean, data_sha256=None),
                               after_apply=active),
                   installed=dict(version="1.2.0.7", sha256="f"*64))
        for control in (None, "seed_failed"):
            phases = {k: dict(v, data_sha256=None) for k, v in row["phases"].items()}
            probe = dict(row, phases=phases, fresh_session=True)
            if control:
                probe["main_control"] = control
            with self.subTest(control=control):
                self.assertEqual(lab.install_evidence(probe)["status"], "unconfirmed")
        row["main_control"] = "verified"
        self.assertEqual(lab.install_evidence(row)["status"], "unconfirmed")
        row["fresh_session"] = True
        self.assertEqual(lab.install_evidence(row)["status"], "verified")

    def test_info_requires_unique_active_extension_and_version(self):
        info = (b'name                         : "CovCombined"\r\n'
                b'version                      : "1.2.0.7"\r\n'
                b'active                       : yes\r\n')
        lab.verify_info(info, "1.2.0.7")
        for invalid in (info.replace(b"yes", b"no"), info.replace(b"CovCombined", b"Other"),
                        info.replace(b"1.2.0.7", b"1.2.0.8"), info.split(b"active")[0],
                        info + b"active : yes\r\n"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                lab.verify_info(invalid, "1.2.0.7")

    def test_equal_counts_cannot_hide_changes_on_refusal(self):
        for field in ("config_sha256", "data_sha256", "generation_sha256"):
            with self.subTest(field=field), self.assertRaises(ValueError):
                lab.verify_refusal(self.clean, {**self.clean, field: "d"*64})

    def test_refusal_must_preserve_main_control_in_new_session(self):
        with self.assertRaisesRegex(ValueError, "main control changed"):
            self.refused_attempt("cfe", "load", self.clean, {"main": "22222222-2222-4222-8222-222222222222"})

    def test_com_failure_preserves_observed_sql_phase(self):
        with self.assertRaisesRegex(ValueError, "fresh COM session failed"):
            self.refused_attempt("cfe", "load", self.clean, ValueError("fresh COM session failed"))
        self.assertEqual(self.row["main_control"], "verify_failed")
        self.assertEqual(self.row["refusal"], "not_registered")
        self.assertEqual(self.row["phases"]["after_import"], dict(self.clean, data_sha256=None))

    def test_registration_must_be_unique(self):
        value = "11111111-1111-4111-8111-111111111111"
        line = f"cluster : {value}\r\n"
        self.assertEqual(value, lab.identifier(line, "cluster"))
        for invalid in ("", line + line, line.replace("1", "0").replace("4", "0").replace("8", "0")):
            with self.assertRaises(ValueError):
                lab.identifier(invalid, "cluster")

    def test_refusal_cannot_leave_stage_or_registration(self):
        empty = self.clean["counts"]
        lab.retained_state(empty, empty.copy())
        for table in lab.TABLES:
            changed = {**empty, table: empty[table]+1}
            with self.assertRaises(ValueError):
                lab.retained_state(empty, changed)
            if table != "Config":
                with self.assertRaises(ValueError):
                    lab.retained_state(changed, changed)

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
