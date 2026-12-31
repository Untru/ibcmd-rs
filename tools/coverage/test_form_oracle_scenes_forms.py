"""Offline checks for stage 2 form probes and the combined collection."""

import contextlib
import io
import json
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import form_oracle_rest as rest
import form_oracle_scenes as lists


# Case names and both XML hashes of the dynamic list at 52c342954.
DIGESTS = {
    "2.20": "f285f5d5e6571fc789090f11b12a80cc39a43ed5e931bb79e0c0fea1eb2de2a1",
    "2.21": "4ff2830b6be6287630ad8716f29291b28095cc99107a2b9f6207c9d5486a3580",
    "2.22": "b3dfad4949983dcd660f9ac3172906314b27070dcb0aa1c5c2bb330f5d11ca98",
}


def planned(scene, version):
    scenes = rest.scene_module()
    plan = scenes.plan(rest.inventory(), scene)
    domains = scenes.declare_domains(rest.domains(), scene)
    return scenes.cases(plan, version, domains, scene)


class SceneTests(unittest.TestCase):
    def test_all_includes_unchanged_dynamic_list(self):
        for version, digest in DIGESTS.items():
            cases = planned("dynamic-list", version)
            sha = rest.fo.sha256_text
            self.assertEqual(sha("\n".join(f"{c.name}\t{sha(c.control)}\t{sha(c.variant)}"
                                           for c in cases)), digest)
            combined = planned("all", version)
            self.assertEqual([c for c in combined if c.key in lists.FEATURES], cases)
            self.assertEqual(combined, cases + planned("forms", version)
                             + planned("commands", version) + planned("values", version)
                             + planned("settings", version) + planned("cells", version))
            self.assertEqual(len({c.name for c in combined}), len(combined))

    def test_plan_accounts_for_stage_two(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rest.main(["plan", "--scene", "all"])
        plan = json.loads(out.getvalue())["features"]
        self.assertFalse([k for k, row in plan.items() if row.get("reason") == "stage 2"])
        pairs = {(c.key, c.host) for c in planned("all", "2.20")}
        self.assertEqual(pairs, {(k, h) for k, row in plan.items() if row["account"] == "scene"
                                 for h in row["hosts"]})
        self.assertEqual(plan["FormStandardCommandSource.excludedCommands"]["hosts"], ["Form", "Table"])
        self.assertEqual({k for k, h in pairs if h == "GeographicalSchemaField"},
                         {"GeographicalMapFieldExtInfo." + name for name in ("borderColor", "output")})

    def test_unprobed_rows_and_prior_measurements(self):
        inventory = rest.inventory()
        plan = rest.scene_module().plan(inventory, "all")
        remaining = {k for k, row in inventory.items() if row.get("reason") == "stage 2"
                     and plan[k]["account"] != "scene"}
        prior = {k for k in remaining if plan[k]["account"] == "stage1"}
        for build in ("8.3.27.2214", "8.5.1.1621", "8.5.4.2145"):
            data = rest.read(rest.DATA / f"form-oracle-rest-{build}.json")
            self.assertEqual(prior, {r["feature"] for r in data["platforms"][0]["records"]
                                     if r["hostKind"] == "GeographicalSchemaField"
                                     and r["status"] == "measured"
                                     and r.get("feature", "").startswith("GeographicalMapFieldExtInfo.")})
        self.assertEqual(len(prior), 9)
        # One of the forty left the remainder for the cells scene.
        self.assertEqual(len(remaining - prior), 37)
        for key in remaining - prior:
            self.assertIn(plan[key]["status"], ("not_probed", "not_stored", "derived", "no_xml"))
            self.assertTrue(plan[key]["reason"], key)
            self.assertFalse(plan[key]["hosts"], key)

    def test_every_row_has_a_verdict_or_a_scene(self):
        scenes = rest.scene_module()
        inventory = rest.inventory()
        plan = scenes.plan(inventory, "all")
        self.assertFalse({k for k, row in plan.items() if row["account"] == "transient"})
        self.assertEqual({k for k, row in plan.items() if row["account"] == "not_probed"},
                         scenes.ELEMENT_TYPES | scenes.EXTENSION_ROWS)
        self.assertFalse({k for k, row in plan.items() if row["account"] not in scenes.KNOWN_ACCOUNTS})
        self.assertFalse({k for k, row in plan.items() if not row.get("reason") and row["account"] == "not_probed"})

    def test_unknown_account_is_an_error(self):
        scenes = rest.scene_module()
        with patch.object(scenes, "disposition", return_value=("bogus", "not a verdict")):
            with self.assertRaisesRegex(ValueError, "unknown account"):
                scenes.plan(rest.inventory(), "all")

    def test_unknown_nested_verdict_is_an_error(self):
        scenes = rest.scene_module()
        bad = {"8.3": ("not_stored", "old"), "8.5": ("bogus", "new")}
        with patch.dict(scenes.BUILD_VERDICTS, {"Table.complexSettingsViewMode": bad}):
            with self.assertRaisesRegex(ValueError, "unknown account"):
                scenes.plan(rest.inventory(), "all")

    def test_single_scene_plan_keeps_the_rows_it_had(self):
        scenes = rest.scene_module()
        inventory = rest.inventory()
        plan = scenes.plan(inventory, "forms")
        # A row the combined plan disposes stays as stage 1 left it.
        self.assertEqual(plan["Form.interfaceType"]["account"], "supplement")
        self.assertEqual(plan["Group.degeneratable"]["account"], "transient")
        for key in ("Form.interfaceType", "Group.degeneratable"):
            self.assertEqual(plan[key], inventory[key])
        self.assertEqual(scenes.plan(inventory, "all")["Form.interfaceType"]["account"], "not_stored")

    def test_expected_hosts(self):
        expected = {
            "CatalogForm": ("CatalogFormExtInfo", "useForFoldersAndItems"),
            "ChartOfCharacteristicTypesForm": ("ChartOfCharacteristicTypesFormExtInfo", "useForFoldersAndItems"),
            "DocumentForm": ("DocumentFormExtInfo", "autoTime repostOnWrite usePostingMode"),
            "ReportForm": ("ReportFormExtInfo", "reportResult detailsInformation settingsForm "
                           "currentVariantPresentationField showState userSettingsGroup "
                           "reportResultViewMode viewModeApplicationOnSetReportResult"),
            "SettingsComposerForm": ("SettingsComposerFormExtInfo", "userSettingsGroup"),
            "ButtonGroup": ("ButtonGroupExtInfo", "commandSource"),
            "CommandBar": ("CommandBarExtInfo", "commandSource"),
            "Popup": ("PopupGroupExtInfo", "commandSource"),
            "ValueListAttribute": ("ValueListExtInfo", "itemValueType"),
            "GeographicalSchemaField": ("GeographicalMapFieldExtInfo", "borderColor output"),
        }
        pairs = {(cls + "." + name, host) for host, (cls, names) in expected.items()
                 for name in names.split()}
        pairs.update(("FormStandardCommandSource.excludedCommands", h) for h in ("Table", "Form"))
        pairs.update((k, "CommandInterfaceForm") for k in (
            "Form.commandInterface", "FormCommandInterface.navigationPanel", "FormCommandInterface.commandBar",
            "FormCommandInterfaceItems.cmiFragmentRecord", "FormCommandInterfaceItem.command",
            "FormCommandInterfaceItem.commandParameter", "FormCommandInterfaceItem.group",
            "FormCommandInterfaceItem.index", "FormCommandInterfaceItem.type", "FormCommandInterfaceItem.userVisible"))
        pairs.update((k, "MobileCommandBarForm") for k in (
            "Form.mobileDeviceCommandBarContent", "ValueListItem.value",
            "ValueListItem.presentation", "ValueListItem.checkState"))
        pairs.update({("Form.settingsStorage", "Form"), ("Form.conditionalAppearance", "ConditionalAppearanceForm"),
                      ("InputFieldExtInfo.choiceForm", "InputField"), ("AccountTypeValue.value", "InputField"),
                      ("ValueListItem.presentation", "InputField"), ("ValueListItem.checkState", "InputField")})
        # The settings scene: a button parameter, an addition source of every
        # kind, the settings document of every settings attribute, one list.
        pairs.add(("Button.parameter", "Button"))
        pairs.update(("Addition.source", kind) for kind in (
            "SearchStringAddition", "ViewStatusAddition", "SearchControlAddition"))
        pairs.update((name + "." + member, attribute) for name, member, attribute in (
            ("ChartExtInfo", "chart", "ChartSettingsAttribute"),
            ("GanttChartExtInfo", "ganttChart", "GanttChartSettingsAttribute"),
            ("DendrogramExtInfo", "dendrogram", "DendrogramSettingsAttribute"),
            ("PlannerExtInfo", "plannerSettings", "PlannerSettingsAttribute"),
            ("GeographicalSchemaExtInfo", "geographicalSchema", "GeographicalSchemaSettingsAttribute"),
            ("GraphicalSchemeExtInfo", "graphicalScheme", "GraphicalSchemeSettingsAttribute"),
            ("SpreadsheetDocumentExtInfo", "spreadsheetData", "SpreadsheetDocumentSettingsAttribute")))
        pairs.add(("DynamicListExtInfo.listSettings", "DynamicListAttribute"))
        self.assertEqual(pairs, {(c.key, c.host) for c in planned("all", "2.20")
                                 if c.key not in lists.FEATURES and not c.cells})

    def test_one_property_per_probe(self):
        for version in DIGESTS:
            for case in planned("all", version):
                if case.key in lists.FEATURES:
                    continue
                if case.cells:
                    # A cell probe supplies no element: it patches a stored body.
                    continue
                # A bag probe reads its property by a pair key, an element probe
                # by its place: both are checked by the one-element rule below.
                # A candidate bag probe carries the shape it was tried with; an
                # element probe of the settings scene names its evidence alone.
                if case.bags:
                    self.assertEqual(bool(case.alternatives), case.evidence == "candidate", case.key)
                for probe in (case, *case.alternatives):
                    def split(xml):
                        root = ET.fromstring(xml)
                        self.assertEqual(root.get("version"), version)
                        node = rest.host_node(rest.target(root, probe.host), probe.container)
                        children = [x for x in node if x.tag.split("}")[-1] == probe.tag]
                        for child in children:
                            node.remove(child)
                        ET.indent(root)
                        return ET.tostring(root), [ET.tostring(x) for x in children]

                    before, old = split(probe.control)
                    after, new = split(probe.variant)
                    self.assertEqual(before, after, case.key)
                    self.assertEqual(len(new), 1, case.key)
                    self.assertNotEqual(old, new, case.key)
                    self.assertIn(probe.fragment, probe.variant)

    def test_cell_probes_patch_a_body(self):
        """A cell probe carries the cell's path and no supplied element."""
        for case in planned("cells", "2.20"):
            self.assertTrue(case.cells)
            self.assertFalse(case.bags)
            self.assertEqual(case.control, case.variant)
            self.assertEqual(case.anchor, "")
            self.assertEqual(case.evidence, "repository")

    def test_families_and_domains(self):
        scenes = rest.scene_module()
        domains = scenes.declare_domains(rest.domains(), "all")
        for scene in ("forms", "commands", "values"):
            cases = planned(scene, "2.20")
            self.assertEqual(cases, [c for group in rest.families(cases) for c in group])
            for group in rest.families(cases):
                first = group[0]
                # A required element has no neutral control: each value is the other's.
                controls = 2 if first.key == "FormCommandInterfaceItem.type" else 1
                self.assertEqual(len({c.control for c in group}), controls, first.key)
                self.assertGreaterEqual(len({c.fragment for c in group}), 2, first.key)
                if first.kind in domains:
                    self.assertEqual({c.label for c in group},
                                     {"enum_" + v for v in domains[first.kind]}, first.key)
                if first.kind in ("boolean", "AdjustableBoolean"):
                    self.assertEqual({c.label for c in group}, {"true", "false"})
        self.assertEqual(set(domains["AutoTimeMode"]),
                         {"DontUse", "CurrentOrFirst", "First", "CurrentOrLast", "Last"})
        self.assertEqual(set(domains["PostingModeUse"]), {"Auto", "Ask", "Regular", "RealTime"})
        self.assertEqual(set(domains["AutoShowStateMode"]), {"Auto", "Show", "DontShow", "ShowOnComposition"})
        domains.declare("CommandKind", ["One", "Two", "Three"], "installed")
        scenes.declare_domains(domains, "commands")
        self.assertEqual(domains["CommandKind"], ["One", "Two", "Three"])

    def test_hosts_and_metadata(self):
        scenes = rest.scene_module()
        template = rest.ROOT / "tests/fixtures/file-infobase/default-button-xml/Configuration.xml"
        for scene in ("forms", "commands", "values", "all"):
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                config = root / "Configuration.xml"
                config.write_bytes(template.read_bytes())
                scenes.write_metadata(root, "2.21", scene)
                with self.assertRaisesRegex(ValueError, "unexpected probe configuration"):
                    scenes.write_metadata(root, "2.21", scene)
                children = ET.parse(config).find(".//{*}ChildObjects")
                types = set()
                for path in root.rglob("*.xml"):
                    if path == config:
                        continue
                    doc = ET.parse(path).getroot()
                    self.assertEqual(doc.get("version"), "2.21")
                    if path.parent.parent == root:
                        kind = doc[0].tag.split("}")[-1]
                        self.assertIn(path.stem, [x.text for x in children.findall("{*}" + kind)])
                        types.update("cfg:" + x.get("name") for x in doc.iterfind(".//{*}GeneratedType"))
                for case in planned(scene, "2.21"):
                    form = ET.fromstring(case.variant)
                    if case.host in scenes.MAIN_TYPES:
                        main = form.find("{*}Attributes/{*}Attribute[{*}MainAttribute='true']")
                        self.assertEqual(main.findtext("{*}Type/{*}Type"), scenes.MAIN_TYPES[case.host])
                    for node in form.findall("{*}Attributes/{*}Attribute/{*}Type/{*}Type"):
                        if node.text.startswith("cfg:") and node.text != "cfg:DynamicList":
                            self.assertIn(node.text, types)
                    if case.tag == "ChoiceForm":
                        _, owner, _, name = form.findtext(".//{*}ChoiceForm").split(".")
                        self.assertTrue((root / "Catalogs" / owner / "Forms" / name / "Ext/Form.xml").is_file())
                    if case.tag == "SettingsStorage":
                        _, store = form.findtext("{*}SettingsStorage").split(".")
                        self.assertTrue((root / "SettingsStorages" / (store + ".xml")).is_file())
                    if case.host == "ReportForm" and case.tag in scenes.REFERENCES:
                        ref = form.findtext("{*}" + case.tag)
                        self.assertIn(ref, {x.get("name") for x in form.iter()})

    def test_item_records_and_nested_values(self):
        # The process fixture only models list, attribute and event records.
        # Exercise the other item locators independently of that projection.
        for case in planned("all", "2.20"):
            if case.cells:
                continue
            if case.host not in ("ButtonGroup", "CommandBar", "Popup", "GeographicalSchemaField",
                                 "InputField", "Table"):
                continue

            def item(xml, token):
                node = rest.target(ET.fromstring(xml), case.host)
                body = '{4,{root,{' + node.get("id") + ',"ProbeTarget",' + token + '}},module}'
                return dict(raw_body=body, exported_xml=xml)

            row = rest.measure(case, item(case.control, "before"), item(case.variant, "after"), None)
            self.assertEqual(row["status"], "measured", case.key)
            self.assertEqual(row["xmlExport"], "present", case.key)
            self.assertNotIn("normalized", row)
            self.assertEqual(row["diffs"][0]["path"], "[2]")

    def test_document_root_bag(self):
        # FormRootPropertyBagSchema::COUNT_SLOT and DOCUMENT_REPOST_ON_WRITE_KEY.
        case = next(c for c in planned("forms", "2.20") if c.tag == "RepostOnWrite" and c.label == "false")

        def item(xml, value):
            root = "0," * 18 + '1,4,{"B",' + value + '},{0,1,0}'
            return dict(raw_body="{4,{" + root + "},module}", exported_xml=xml)

        row = rest.measure(case, item(case.control, "1"), item(case.variant, "0"), None)
        self.assertEqual(row["status"], "measured")
        self.assertFalse(row["diffs"])
        change, = row["bagDiffs"]
        self.assertEqual((change["bagStart"], change["bagKey"]), (18, "4"))

    def test_frame_changes_are_inside_the_measured_record(self):
        for case in planned("all", "2.20"):
            if case.key not in ("FormCommandInterfaceItem.index", "Form.conditionalAppearance"):
                continue
            panel = case.host == "CommandInterfaceForm"

            def item(xml, value):
                attrs, index = ("0", value) if panel else (value, "0")
                body = "{4,{root},module,{attrs," + attrs + "},0,0,{0,1,{" + index + "}},{0,0},0,0}"
                return dict(raw_body=body, exported_xml=xml)

            row = rest.measure(case, item(case.control, "1"), item(case.variant, "2"), None)
            self.assertEqual(row["status"], "measured", case.key)
            self.assertFalse(row["outsideRecord"])
            self.assertEqual(row["diffs"][0]["path"], "[6][2][0]" if panel else "[3][1]")

    def test_run_and_build(self):
        for scene, spec in (("forms", "8.3.27.9999:2.20"), ("commands", "8.5.1.9999:2.21"),
                            ("values", "8.5.4.9999:2.22"), ("all", "8.5.4.9999:2.22")):
            with self.subTest(scene=scene):
                if scene == "all":
                    error = io.StringIO()
                    with contextlib.redirect_stderr(error), self.assertRaises(SystemExit):
                        self.run_scene(scene, spec)
                    self.assertIn("cells", error.getvalue())
                    # Exercise every XML scene of the combined plan on this build.
                    for part in ("dynamic-list", "forms", "commands", "values", "settings"):
                        self.run_scene(part, spec)
                else:
                    self.run_scene(scene, spec)

    def run_scene(self, scene, spec):
        script = Path(__file__).with_name("fake_form_ibcmd.py").resolve()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            profile = rest.profile(spec, root)
            exe = Path(profile.ibcmd_path)
            exe.parent.mkdir(parents=True)
            exe.touch()
            work = root / "work"

            def session(args, info):
                obj = rest.Native(rest.replace(profile, ibcmd_path=sys.executable), work, 0, 30)
                obj.executable = [sys.executable, str(script)]
                obj.scene = args.scene
                return obj

            with patch.object(rest, "open_session", session):
                rest.main(["run", "--work", str(work), "--ibcmd-root", str(root),
                           "--min-free-gb", "0", "--scene", scene, "--platforms", spec])
            rest.main(["build", "--work", str(work)])
            manifest = rest.read(work / "manifest.json")
            self.assertEqual(manifest["scene"], scene)
            self.assertIn("form_oracle_scenes_forms.py", manifest["sources"])
            report = rest.read(work / f"slim-{profile.version}.json")
            # A repeated build of the same scene replaces its own reports.
            full = rest.read(work / f"form-oracle-rest-{profile.version}.json")
            rest.main(["build", "--work", str(work)])
            self.assertEqual(rest.read(work / f"form-oracle-rest-{profile.version}.json"), full)
            self.assertEqual(rest.read(work / f"slim-{profile.version}.json"), report)
            platform, = report["platforms"]
            cases = planned(scene, profile.xml_version)
            self.assertEqual(platform["probeCount"], len(cases))
            self.assertEqual({(case.key, case.host) for case in cases},
                             {(r["feature"], r["hostKind"]) for r in platform["records"]})
            self.assertTrue(platform["pathBase"].startswith(f"Scene {scene}."))
            self.assertNotIn("native_error", platform["stats"])
            for record in platform["records"]:
                self.assertEqual(record["features"][record["feature"]], "owner", record["feature"])


class MergeTests(unittest.TestCase):
    build = "8.3.27.9999"

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.out = root / "out"
        self.inputs = {}
        plan = rest.scene_module().plan(rest.inventory(), "all")
        for scene in ("dynamic-list", "forms", "commands", "values", "settings", "cells"):
            features = {k: v for k, v in plan.items() if v.get("scene") == scene}
            records = [dict(feature=k, hostKind=h, status="measured")
                       for k, row in features.items() for h in row["hosts"]]
            platform = dict(platform=self.build, xmlVersion="2.20", compatibilityMode="Version8_3_27",
                            ibcmdSha256="a" * 64, pathBase=f"Scene {scene}.", insertionPoints={},
                            bagKeyFeatures={}, stats={"measured": len(records)}, records=records)
            self.inputs[root / scene] = dict(schemaVersion=5, features=features, platforms=[platform],
                                             provenance={"probe": scene}, source=dict(
                                                 product="test", release=self.build, derivation="synthetic"))

    def merge(self):
        for folder, report in self.inputs.items():
            folder.mkdir(exist_ok=True)
            rest.save(folder / f"slim-{self.build}.json", report)
        rest.main(["merge-scenes", "--in", *map(str, self.inputs), "--out", str(self.out)])

    def test_merge_and_repeat(self):
        first = next(iter(self.inputs.values()))["platforms"][0]
        first["records"][0].update(status="not_probed", reason="no accepted shape")
        first["records"][1].update(status="shape_unproven", attemptCounts={"ignored": 2})
        first["stats"].update(measured=len(first["records"]) - 2, not_probed=1, shape_unproven=1)
        self.merge()
        file = self.out / f"form-oracle-scenes-{self.build}.json"
        data = file.read_bytes()
        result = json.loads(data)
        self.assertEqual(result["source"]["release"], self.build)
        platform, = result["platforms"]
        self.assertEqual(platform["platform"], self.build)
        features = result["features"]
        self.assertEqual(len(features), 132)
        self.assertEqual(features[first["records"][0]["feature"]]["reason"], "no accepted shape")
        self.assertEqual(features[first["records"][1]["feature"]]["reason"], "2 ignored")
        for key, row in features.items():
            self.assertNotEqual(row["account"], "stage1")
            if row["status"] != "measured":
                self.assertTrue(row["reason"], key)
                self.assertNotEqual(row["reason"], "stage 2")
        for folder, report in self.inputs.items():
            scene = platform["scenes"][folder.name]
            self.assertEqual(scene["provenance"], report["provenance"])
            records = report["platforms"][0]["records"]
            self.assertEqual(scene["records"], records)
            self.assertIn(rest.encode(records).strip(), data)
            for record in records:
                self.assertEqual(features[record["feature"]]["status"], record["status"])
        self.inputs = dict(reversed(self.inputs.items()))
        self.merge()
        self.assertEqual(file.read_bytes(), data)

    def test_three_verdicts_are_published(self):
        self.merge()
        features = rest.read(self.out / f"form-oracle-scenes-{self.build}.json")["features"]
        self.assertTrue({"not_stored", "derived", "no_xml"} <= {row["account"] for row in features.values()})
        self.assertEqual(features["FormItem.origin"]["place"], {"FormItem": ["[2]"]})
        self.assertEqual(features["FormItem.origin"]["status"], "derived")
        self.assertEqual(features["CommandBarHolder.topCommandBar"]["status"], "no_xml")

    def test_verdict_differs_by_build(self):
        other = "8.5.4.9999"
        for folder, report in self.inputs.items():
            folder.mkdir(exist_ok=True)
            rest.save(folder / f"slim-{self.build}.json", report)
            twin = json.loads(json.dumps(report))
            twin["platforms"][0].update(platform=other, xmlVersion="2.22",
                                        compatibilityMode="Version8_5_4")
            twin["source"] = dict(twin["source"], release=other)
            rest.save(folder / f"slim-{other}.json", twin)
        rest.main(["merge-scenes", "--in", *map(str, self.inputs), "--out", str(self.out)])
        old = rest.read(self.out / f"form-oracle-scenes-{self.build}.json")["features"]
        new = rest.read(self.out / f"form-oracle-scenes-{other}.json")["features"]
        self.assertEqual((old["Table.complexSettingsViewMode"]["account"],
                          old["Table.complexSettingsViewMode"]["status"]), ("not_stored", "not_stored"))
        self.assertEqual((new["Table.complexSettingsViewMode"]["account"],
                          new["Table.complexSettingsViewMode"]["status"]), ("derived", "derived"))
        self.assertNotEqual(old["Table.complexSettingsViewMode"]["reason"],
                            new["Table.complexSettingsViewMode"]["reason"])

    def test_absent_build_drops_the_place(self):
        other = "8.5.4.9999"
        key = "ValueListItem.value"
        values = next(folder for folder in self.inputs if folder.name == "values")
        for folder, report in self.inputs.items():
            folder.mkdir(exist_ok=True)
            twin = json.loads(json.dumps(report))
            twin["platforms"][0].update(platform=other, xmlVersion="2.22",
                                        compatibilityMode="Version8_5_4")
            twin["source"] = dict(twin["source"], release=other)
            if folder == values:
                record = next(r for r in report["platforms"][0]["records"] if r["feature"] == key)
                record.update(status="absent", reason="no such record in this build")
            rest.save(folder / f"slim-{self.build}.json", report)
            rest.save(folder / f"slim-{other}.json", twin)
        rest.main(["merge-scenes", "--in", *map(str, self.inputs), "--out", str(self.out)])
        old = rest.read(self.out / f"form-oracle-scenes-{self.build}.json")["features"][key]
        new = rest.read(self.out / f"form-oracle-scenes-{other}.json")["features"][key]
        self.assertEqual(old["status"], "absent")
        self.assertEqual(old["reason"], "no such record in this build")
        self.assertNotIn("place", old)
        self.assertNotIn("note", old)
        self.assertEqual(new["status"], "measured")
        self.assertEqual(new["place"], {"MobileCommandBarForm": ["[52][3]"]})

    def test_one_measured_host_is_enough(self):
        key = "ValueListItem.checkState"
        values = next(r for f, r in self.inputs.items() if f.name == "values")["platforms"][0]
        hosts = [r for r in values["records"] if r["feature"] == key]
        self.assertEqual(len(hosts), 2)
        for lost in hosts:
            for record in hosts:
                record.update(status="measured")
                record.pop("reason", None)
            lost.update(status="no_storage_change", reason="accepted, not stored in this host")
            self.merge()
            row = rest.read(self.out / f"form-oracle-scenes-{self.build}.json")["features"][key]
            self.assertEqual(row["status"], "measured")
            self.assertNotIn("reason", row)

    def test_duplicate_feature_across_scenes(self):
        a, b, *_ = self.inputs.values()
        b["platforms"][0]["records"].append(a["platforms"][0]["records"][0])
        with self.assertRaisesRegex(ValueError, "feature"):
            self.merge()

    def test_missing_scene(self):
        self.inputs.popitem()
        with self.assertRaisesRegex(ValueError, "scene"):
            self.merge()

    def test_missing_record(self):
        next(iter(self.inputs.values()))["platforms"][0]["records"].pop()
        with self.assertRaisesRegex(ValueError, "missing record"):
            self.merge()

    def test_a_record_of_another_host_does_not_stand_in(self):
        folder = next(f for f in self.inputs if f.name == "settings")
        records = self.inputs[folder]["platforms"][0]["records"]
        addition = [r for r in records if r["feature"] == "Addition.source"]
        self.assertEqual([r["hostKind"] for r in addition],
                         ["SearchStringAddition", "ViewStatusAddition", "SearchControlAddition"])
        addition[-1]["hostKind"] = addition[0]["hostKind"]
        with self.assertRaisesRegex(ValueError, "repeated record.*Addition.source"):
            self.merge()
        self.assertFalse(self.out.exists())

    def test_extra_build(self):
        folder = next(iter(self.inputs))
        folder.mkdir()
        rest.save(folder / "slim-8.3.27.9998.json", {})
        with self.assertRaisesRegex(ValueError, "build"):
            self.merge()
        self.assertFalse(self.out.exists())

    def test_mismatched_build_facts(self):
        next(iter(self.inputs.values()))["platforms"][0]["ibcmdSha256"] = "b" * 64
        with self.assertRaisesRegex(ValueError, "build"):
            self.merge()


if __name__ == "__main__":
    unittest.main()
