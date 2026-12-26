"""Offline checks of the #1437 XML -> EDT -> XML test itself."""
from pathlib import Path
import tempfile
import unittest

import property_edt as edt
import property_pilot as pilot


class EdtControls(unittest.TestCase):
    def test_selection_is_independent_of_the_cf_and_file_counts(self):
        self.assertEqual([(c.field, c.server, c.new) for c in edt.controls()], [
            (pilot.CLIENT, "true", "true"), (pilot.CLIENT, "false", "true"),
            ("CheckUnique", "true", "false"), ("Autonumbering", "true", "false"),
            ("CodeLength", "true", "11"), ("LevelCount", "true", "3"),
            (pilot.CLIENT, "true", "false"), (pilot.CLIENT, "false", "false"),
            ("LevelCount", "true", "1"), ("CodeLength", "true", "3"),
            ("CodeLength", "true", "0"),
        ])

    def test_edt_sparsity_keeps_level_count_and_nonzero_code(self):
        fields = {"Server": "false", pilot.CLIENT: "true", "LevelCount": "2",
                  "CodeLength": "0", "CheckUnique": "false", "Autonumbering": "true"}
        self.assertEqual(edt.sparse(fields), {
            "Server": None, pilot.CLIENT: "true", "LevelCount": "2",
            "CodeLength": None, "CheckUnique": None, "Autonumbering": "true"})
        self.assertEqual(edt.sparse({"CodeLength": "3"}), {"CodeLength": "3"})

    def test_missing_is_not_an_empty_or_duplicate_field(self):
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            path = folder / "src/CommonModules/CovServer_true/CovServer_true.mdo"
            path.parent.mkdir(parents=True)

            def read(body):
                path.write_text('<CommonModule uuid="id"><name>CovServer_true</name>'
                                + body + '</CommonModule>', encoding="utf8")
                return edt.observe(folder, pilot.MODULE, edt=True)

            self.assertEqual(read("<server>true</server>"), {
                "uuid": "id", "name": "CovServer_true", "Server": "true", pilot.CLIENT: None})
            self.assertEqual(read("<server/>")["Server"], "")
            with self.assertRaisesRegex(ValueError, "server"):
                read("<server>true</server><server>true</server>")

    def test_cannot_pass_by_replaying_original_xml(self):
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            project = folder / "converted"
            for name in ("src/Configuration/Configuration.mdo", ".project",
                         "DT-INF/PROJECT.PMF", ".ibcmd-provenance/manifest.json"):
                path = project / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(name.encode())
            fresh = folder / "clean"
            edt.clean_input(project, fresh)
            self.assertFalse((fresh / ".ibcmd-provenance").exists())
            self.assertTrue((project / ".ibcmd-provenance/manifest.json").exists())
            self.assertEqual({p.relative_to(fresh).as_posix() for p in fresh.rglob("*")
                              if p.is_file()}, {".project", "DT-INF/PROJECT.PMF",
                                                "src/Configuration/Configuration.mdo"})
