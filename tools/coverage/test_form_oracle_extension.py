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
ENTRIES = ("ExtensionUserChangedPropertyEntry.key", "ExtensionUserChangedPropertyEntry.value")
WIDTHS = {"Form.width": "{*}Width", "InputFieldExtInfo.width": "{*}ChildItems/{*}InputField/{*}Width"}
MODES = {"Before", "After", "Override", "ChangeAndValidate"}


class ExtensionTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.work = self.root / "work"
        self.scenes = rest.scene_module()
        self.plan = self.scenes.plan(rest.inventory(), "extension")

    def test_pairs(self):
        self.assertEqual({k for k, v in self.plan.items() if v["account"] == "scene"},
                         {BASE, EVENT, COMMAND, HANDLERS})
        for spec in BUILDS:
            version = spec.split(":")[1]
            enums = self.scenes.declare_domains(rest.domains(), "extension")
            cases = self.scenes.cases(self.plan, version, enums, "extension")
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
                    self.assertEqual(second.get("callType"), "After")
                    self.assertNotEqual(first.text, second.text)
                    command.remove(second)
                else:
                    path = "{*}BaseForm/{*}Width" if c.key == BASE else WIDTHS[c.key]
                    if c.key != BASE:
                        self.assertIsNotNone(a.findtext(path))
                        self.assertEqual(a.findtext(path), a.findtext("{*}BaseForm/" + path))
                    self.assertNotEqual(a.findtext(path), b.findtext(path))
                    b.find(path).text = a.findtext(path)
                self.assertEqual(ET.tostring(a), ET.tostring(b))
        self.assertIn("second Action replaces the first", self.plan[HANDLERS]["note"])

    def test_adopted_width_evidence(self):
        cases = self.scenes.cases(self.plan, "2.20", {}, "extension")
        widths = {c.key: c for c in cases if c.key in WIDTHS}
        self.assertEqual(widths.keys(), WIDTHS.keys())
        self.assertIn("BaseForm record stays the same", self.plan["Form.extensionForm"]["reason"])
        for key in ENTRIES:
            self.assertEqual(self.plan[key]["status"], "not_probed")
        probes = {}
        for key, c in widths.items():
            def item(xml):
                width = ET.fromstring(xml).findtext(WIDTHS[key])
                return dict(raw_body="{4,{" + width + ",0}}", exported_xml=xml)
            probes[key] = rest.measure(c, item(c.control), item(c.variant), None)
        for extra in (False, True):
            if extra:
                probes["Form.width"]["diffs"].append(dict(path="[1][1]", control="0", probe="1"))
            rows = self.scenes.extension.declarations(self.plan, probes)
            for key in ENTRIES:
                self.assertEqual(rows[key]["status"], "not_probed" if extra else "not_stored")
                self.assertIn("adoptedPropertyProbes", rows[key]["reason"])

    def test_extension_import_failure(self):
        for message in ("[ERROR] Infobase is locked by another process", "[INFO] import started"):
            with self.subTest(message=message):
                session = rest.Native(rest.profile(BUILDS[0], self.root), self.root, 0, 30)
                session.scene = "extension"
                results = [rest.subprocess.CompletedProcess([], 0, "", ""),
                           rest.subprocess.CompletedProcess([], 2, message, "")]
                with patch.object(session, "launch", side_effect=results):
                    _, errors = session._batch({"Probe": "<Form/>"})
                self.assertIsInstance(errors["Probe"], rest.NativeError)
                self.assertIn(message, str(errors["Probe"]))

    def test_license_context_is_not_an_environment_error(self):
        session = rest.Native(None, self.root, 0, 30)
        session.scene = "extension"
        message = "[ERROR] unknown property\n[INFO] license acquired"
        with patch.object(session, "run_attempt", return_value=({}, message)):
            _, errors = session.run_batch({"Probe": "<Form/>"})
        self.assertEqual(errors["Probe"], message)
        with patch.object(session, "run_attempt", return_value=({}, "[ERROR] license unavailable")):
            with self.assertRaisesRegex(RuntimeError, "native environment failure"):
                session.run_batch({"Probe": "<Form/>"})

    def test_private_import_context(self):
        path = "Q:" + r"\Users\Probe Account\work\src"
        text = (f'[INFO] importing "{path}" now\n[INFO] User name: Probe Account\n'
                f'[INFO] Host: TestNode\n[INFO] TestNode\n[INFO] {path}\n[ERROR] file: {path}:7 invalid value')
        with patch.dict(os.environ, COMPUTERNAME="TestNode"):
            self.assertEqual(rest.diagnostic(text, multiline=True),
                             '[INFO] importing "<path>" now\n[INFO] <path>\n[ERROR] file: <path>:7 invalid value')

    def test_call_type_noise_uses_before_baseline(self):
        for key in (EVENT, COMMAND):
            rows = []
            for c in self.scenes.cases(self.plan, "2.20", {}, "extension"):
                if c.key == key:
                    before = c.label == "enum_Before"
                    control = dict(raw_body="{4,{32}}" if before else "{4,{31}}", exported_xml=c.control)
                    variant = dict(raw_body="{4,{31}}" if before else "{4,{32}}", exported_xml=c.variant)
                    rows.append(rest.measure(c, control, variant, None, ["[1][0]"]))
            result = rest.summarize(rows)
            self.assertEqual(result["status"], "ambiguous")
            self.assertIn("varying probe on calibration noise [1][0]", result["reason"])
            self.assertEqual(result["probes"]["enum_Before"]["noise"][0]["control"], "32")

    def merged_features(self, version, plan, published):
        """The features a merge publishes for one build."""
        features = dict(published["features"])
        family = ".".join(version.split(".")[:2])
        for key, row in plan.items():
            if "verdicts" in row:
                # The build's own verdict, spelled out here rather than taken
                # from the production selector.
                verdict = row["verdicts"][family]
                features[key] = dict({k: v for k, v in row.items() if k != "verdicts"}, **verdict)
            elif row["account"] in self.scenes.VERDICTS:
                features[key] = row
        probes = published["platforms"][0]["scenes"]["extension"]["adoptedPropertyProbes"]
        extension = self.scenes.extension.declarations(rest.inventory(), probes)
        for key, row in extension.items():
            # The published report predates the current notes and reasons.
            features[key] = dict(features[key], **row) if key in features else row
        return features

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
            self.assertEqual(platform["probeCount"], 12)
            self.assertEqual(platform["adoptedPropertyProbes"].keys(), WIDTHS.keys())
            self.assertFalse(any("xml" in probe for probe in platform["adoptedPropertyProbes"].values()))
            for key in ENTRIES:
                self.assertEqual(report["features"][key]["status"], "not_stored")
            records = {r["feature"]: r for r in platform["records"]}
            self.assertEqual(set(records), {EVENT, COMMAND, HANDLERS, BASE})
            self.assertEqual(records[BASE]["place"], ["[9]"])
            self.assertEqual(records[BASE]["status"], "measured_container")
            self.assertEqual(records[HANDLERS]["status"], "measured_container")
            self.assertIn('"OracleExtension_Run",2,0,"OracleExtension_After",1',
                          records[HANDLERS]["containerValues"]["BeforeAfter"])
            for key in (EVENT, COMMAND):
                r = records[key]
                self.assertIn("form_extension.rs", r["enumSource"])
                self.assertEqual(r["status"], "measured_container")
                self.assertEqual(set(r["enumMap"]), MODES)
                self.assertEqual(len({str(v) for v in r["enumMap"].values()}), 4)

        folders = set()
        expected = {}
        plan = self.scenes.plan(rest.inventory(), "all")
        out = self.root / "results"
        for spec in BUILDS:
            version = spec.split(":")[0]
            published = rest.read(rest.DATA / f"form-oracle-scenes-{version}.json")
            platform, = published["platforms"]
            # The published reference predates the two additional scenes.
            # Supply their full inventories without inventing measurements.
            for name in ("settings", "cells"):
                if name in platform["scenes"]:
                    continue
                features = {k: dict(v, status="not_probed", reason="offline")
                            for k, v in plan.items() if v.get("scene") == name}
                published["features"].update(features)
                platform["scenes"][name] = dict(
                    provenance={"probe": name}, pathBase=f"Scene {name}.",
                    insertionPoints={}, bagKeyFeatures={}, stats={"not_probed": len(features)},
                    records=[dict(feature=k, status="not_probed", reason="offline")
                             for k in features])
            expected[version] = self.merged_features(version, plan, published)
            for name, scene in platform.pop("scenes").items():
                folder = self.root / name
                folder.mkdir(exist_ok=True)
                folders.add(folder)
                features = {k: v for k, v in published["features"].items() if v.get("scene") == name}
                rest.save(folder / f"slim-{version}.json",
                          dict(published, features=features, provenance=scene["provenance"],
                               platforms=[dict(platform, **scene)]))
        rest.merge_scenes(sorted(folders), out)
        # The published extension scene gives way to the one collected here.
        older = folders - {self.root / "extension"}
        self.assertEqual(len(older), 6)
        for spec in BUILDS:
            version = spec.split(":")[0]
            filename = f"form-oracle-scenes-{version}.json"
            self.assertEqual(rest.read(out / filename)["features"], expected[version])
            # Match the fake executable's digest for the seven-way merge.
            for folder in older:
                path = folder / f"slim-{version}.json"
                data = rest.read(path)
                data["platforms"][0]["ibcmdSha256"] = rest.fo.sha256_text("")
                rest.save(path, data)
        rest.merge_scenes([self.work, *sorted(older)], out)
        for spec in BUILDS:
            version = spec.split(":")[0]
            merged = rest.read(out / f"form-oracle-scenes-{version}.json")
            self.assertEqual(merged["features"][BASE]["status"], "measured_container")
            self.assertEqual(merged["features"]["Form.extensionForm"]["status"], "not_stored")
            for key in ENTRIES:
                self.assertEqual(merged["features"][key]["status"], "not_stored")
            self.assertEqual(merged["platforms"][0]["scenes"]["extension"]["adoptedPropertyProbes"].keys(),
                             WIDTHS.keys())
            self.assertEqual(len(merged["platforms"][0]["scenes"]), 7)
        with self.assertRaisesRegex(ValueError, "missing scenes"):
            rest.merge_scenes([self.work, *sorted(older)[1:]], out)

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
