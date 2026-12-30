"""Offline adopted form probes, including a refused extension import."""

import os
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import form_oracle_rest as rest


BUILDS = ("8.3.27.2214:2.20", "8.5.1.1621:2.21", "8.5.4.2145:2.22")
EVENT = "EventHandlerExtension.callType"
COMMAND = "CommandHandlerExtension.callType"
HANDLERS = "FormExtensionCommandHandlerContainer.handlers"
BASE = "Form.baseForm"
MODES = {"Before", "After", "Override", "ChangeAndValidate"}


class ExtensionTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.work = self.root / "work"
        self.scenes = rest.scene_module()
        self.plan = self.scenes.plan(rest.inventory(), "extension")

    def test_pairs_and_dispositions(self):
        self.assertEqual({k for k, v in self.plan.items() if v["account"] == "scene"},
                         {BASE, EVENT, COMMAND, HANDLERS})
        for key in ("Form.extensionForm", "ExtensionUserChangedPropertyEntry.key",
                    "ExtensionUserChangedPropertyEntry.value"):
            row = self.plan[key]
            self.assertEqual(row["status"], "not_stored")
            for term in ("transient", "Form.xcore", "adopted_form.rs",
                         "extensionForm" if key.startswith("Form.") else "userChangedProperties"):
                self.assertIn(term, row["reason"])
        for spec in BUILDS:
            version = spec.split(":")[1]
            enums = self.scenes.declare_domains(rest.domains(), "extension")
            cases = self.scenes.cases(self.plan, version, enums, "extension")
            self.assertEqual(len(cases), 10)
            for key in (EVENT, COMMAND):
                self.assertEqual({c.label for c in cases if c.key == key}, {"enum_" + m for m in MODES})
            for c in cases:
                a, b = map(ET.fromstring, (c.control, c.variant))
                for form in (a, b):
                    self.assertEqual(form.get("version"), version)
                    self.assertEqual(form.find("{*}BaseForm").get("version"), version)
                if c.key in (EVENT, COMMAND):
                    path = "{*}Events/{*}Event" if c.key == EVENT else "{*}Commands/{*}Command/{*}Action"
                    (left,), (right,) = a.findall(path), b.findall(path)
                    x, y = left.attrib.pop("callType"), right.attrib.pop("callType")
                    self.assertIn(x, MODES - {y})
                    self.assertEqual(c.label, "enum_" + y)
                elif c.key == HANDLERS:
                    command = b.find("{*}Commands/{*}Command")
                    first, second = command.findall("{*}Action")
                    self.assertEqual(first.get("callType"), "Before")
                    self.assertIsNone(second.get("callType"))
                    self.assertNotEqual(first.text, second.text)
                    command.remove(second)
                else:
                    path = "{*}BaseForm/{*}Width"
                    self.assertNotEqual(a.findtext(path), b.findtext(path))
                    b.find(path).text = a.findtext(path)
                self.assertEqual(ET.tostring(a), ET.tostring(b))

    def collect(self, specs, reject=False):
        for spec in specs:
            exe = Path(rest.profile(spec, self.root).ibcmd_path)
            exe.parent.mkdir(parents=True)
            exe.touch()

        def session(args, info):
            spec = info["platform"] + ":" + info["xmlVersion"]
            obj = rest.Native(rest.profile(spec, self.root), self.work, 0, 30)
            obj.executable = [sys.executable, str(Path(__file__).with_name("fake_form_ibcmd.py").resolve())]
            obj.scene = args.scene
            return obj

        with patch.object(rest, "open_session", session), patch.dict(
                os.environ, FAKE_REJECT_EXTENSION="1" if reject else ""):
            rest.main(["run", "--work", str(self.work), "--ibcmd-root", str(self.root),
                       "--min-free-gb", "0", "--scene", "extension", "--platforms", *specs])
        rest.main(["build", "--work", str(self.work)])

    def test_run_build_and_merge(self):
        self.collect(BUILDS)
        for spec in BUILDS:
            version, xml = spec.split(":")
            report = rest.read(self.work / f"slim-{version}.json")
            platform, = report["platforms"]
            self.assertEqual(platform["xmlVersion"], xml)
            self.assertEqual(platform["probeCount"], 10)
            records = {r["feature"]: r for r in platform["records"]}
            self.assertEqual(set(records), {EVENT, COMMAND, HANDLERS, BASE})
            self.assertEqual(records[BASE]["place"], ["[9]"])
            self.assertEqual(records[BASE]["status"], "measured_container")
            self.assertEqual(records[HANDLERS]["status"], "measured_container")
            for key in (EVENT, COMMAND):
                r = records[key]
                self.assertIn("form_extension.rs", r["enumSource"])
                self.assertEqual(r["status"], "measured_container")
                self.assertEqual(set(r["enumMap"]), MODES)
                self.assertEqual(len({str(v) for v in r["enumMap"].values()}), 4)

        folders = set()
        out = self.root / "results"
        for spec in BUILDS:
            version = spec.split(":")[0]
            published = rest.read(rest.DATA / f"form-oracle-scenes-{version}.json")
            platform, = published["platforms"]
            for name, scene in platform.pop("scenes").items():
                folder = self.root / name
                folder.mkdir(exist_ok=True)
                folders.add(folder)
                features = {k: v for k, v in published["features"].items() if v.get("scene") == name}
                rest.save(folder / f"slim-{version}.json",
                          dict(published, features=features, provenance=scene["provenance"],
                               platforms=[dict(platform, **scene)]))
        rest.merge_scenes(sorted(folders), out)
        for spec in BUILDS:
            version = spec.split(":")[0]
            filename = f"form-oracle-scenes-{version}.json"
            self.assertEqual((out / filename).read_bytes(), (rest.DATA / filename).read_bytes())
            # Match the fake executable's digest for the five-way merge.
            for folder in folders:
                path = folder / f"slim-{version}.json"
                data = rest.read(path)
                data["platforms"][0]["ibcmdSha256"] = rest.fo.sha256_text("")
                rest.save(path, data)
        rest.merge_scenes([self.work, *sorted(folders)], out)
        for spec in BUILDS:
            version = spec.split(":")[0]
            merged = rest.read(out / f"form-oracle-scenes-{version}.json")
            self.assertEqual(merged["features"][BASE]["status"], "measured_container")
            self.assertEqual(merged["features"]["Form.extensionForm"]["status"], "not_stored")
            self.assertEqual(len(merged["platforms"][0]["scenes"]), 5)
        with self.assertRaisesRegex(ValueError, "missing scenes"):
            rest.merge_scenes([self.work, *sorted(folders)[1:]], out)

    def test_refusal_keeps_both_streams_and_other_probes(self):
        self.collect(BUILDS[:1], reject=True)
        platform, = rest.read(self.work / "form-oracle-rest-8.3.27.2214.json")["platforms"]
        records = {r["feature"]: r for r in platform["records"]}
        probe = records[EVENT]["probes"]["enum_ChangeAndValidate"]
        self.assertEqual(probe["status"], "refused")
        for text in ("unknown property\ncontinued detail", "[INFO] final import context"):
            self.assertIn(text, probe["message"])
        self.assertNotIn(str(self.root), probe["message"])
        slim = rest.read(self.work / "slim-8.3.27.2214.json")
        event = next(r for r in slim["platforms"][0]["records"] if r["feature"] == EVENT)
        self.assertEqual(event["diagnostics"]["enum_ChangeAndValidate"], probe["message"])
        self.assertEqual(records[EVENT]["incomplete"], ["enum_ChangeAndValidate"])
        self.assertEqual(records[COMMAND]["status"], "measured_container")
        self.assertEqual(records[BASE]["status"], "measured_container")


if __name__ == "__main__":
    unittest.main()
