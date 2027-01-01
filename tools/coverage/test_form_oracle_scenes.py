"""Offline tests for the synthetic scenes of the managed form oracle."""

import base64
import json
import re
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import fake_form_ibcmd as fake
import form_oracle_rest as rest
import form_oracle_scenes as scenes

#: XML version the stage 1 digest is taken for.
STAGE1_VERSION = "2.20"

#: Digest of the stage 1 plan and inputs: case names, control and variant
#: hashes of `rest.generate` for `STAGE1_VERSION` (8854 cases: the 8822 of the
#: measured run and 32 for the events registered in #1646, none changed). A
#: scene must not change it.
EXPECTED_STAGE1_DIGEST = "b2715478df156742e22f2dc029996dcb5e035be5eebdfd65ecf32271ddff7ad6"


def stage1_digest(version=STAGE1_VERSION):
    cases = rest.generate(rest.inventory(), version, rest.domains(None))
    lines = [f"{c.name}\t{rest.fo.sha256_text(c.control)}\t{rest.fo.sha256_text(c.variant)}"
             for c in cases]
    return rest.fo.sha256_text("\n".join(lines))


def scene_plan():
    return scenes.plan(rest.inventory())


def scene_cases(version=STAGE1_VERSION):
    return scenes.cases(scene_plan(), version, scenes.declare_domains(rest.domains(None)))


def without_property(xml, case):
    """The form with every element of the measured property removed."""
    root = ET.fromstring(xml)
    node = rest.host_node(rest.target(root, case.host), case.container)
    for child in list(node):
        if child.tag.split("}")[-1] == case.tag:
            node.remove(child)
    return ET.tostring(root)


class PlanTests(unittest.TestCase):
    def test_scene_replaces_only_its_own_rows(self):
        inventory = rest.inventory()
        plan = scene_plan()
        self.assertEqual(len(plan), len(inventory))
        self.assertEqual(set(scenes.FEATURES),
                         {key for key, row in plan.items() if row["account"] == "scene"})
        self.assertEqual(len(scenes.FEATURES), 24)
        for feature, (host, tag, evidence) in scenes.FEATURES.items():
            row, stage1 = plan[feature], inventory[feature]
            self.assertEqual(row["hosts"], [host])
            self.assertEqual(row["xmlTag"], tag)
            self.assertEqual(row["shapeEvidence"], evidence)
            self.assertEqual(row["scene"], scenes.SCENE)
            self.assertEqual(row["modelType"], stage1["modelType"])
            self.assertEqual(row["collection"], stage1["collection"])
            self.assertEqual(row["group"], stage1["group"])
            self.assertNotIn("reason", row)
            self.assertNotIn("status", row)
            # Stage 1 accounting is untouched: only a scene run replaces it.
            self.assertEqual(stage1["account"], "not_probed")
            self.assertEqual(stage1["reason"], "stage 2")

    def test_hosts_follow_the_declaration(self):
        expected = {
            scenes.ATTRIBUTE: {
                "DynamicListExtInfo.autoFillAvailableFields",
                "DynamicListExtInfo.autoSaveUserSettings",
                "DynamicListExtInfo.calculatedFields",
                "DynamicListExtInfo.customQuery",
                "DynamicListExtInfo.dynamicDataRead",
                "DynamicListExtInfo.fields",
                "DynamicListExtInfo.getInvisibleFieldPresentations",
                "DynamicListExtInfo.keyField",
                "DynamicListExtInfo.keyType",
                "DynamicListExtInfo.mainTable",
                "DynamicListExtInfo.parameters",
                "DynamicListExtInfo.queryText"},
            scenes.TABLE: {
                "DynamicListTableExtInfo.allowGettingCurrentRowURL",
                "DynamicListTableExtInfo.allowRootChoice",
                "DynamicListTableExtInfo.autoRefresh",
                "DynamicListTableExtInfo.autoRefreshPeriod",
                "DynamicListTableExtInfo.choiceFoldersAndItems",
                "DynamicListTableExtInfo.period",
                "DynamicListTableExtInfo.restoreCurrentRow",
                "DynamicListTableExtInfo.showRoot",
                "DynamicListTableExtInfo.topLevelParent",
                "DynamicListTableExtInfo.updateOnDataChange",
                "DynamicListTableExtInfo.userSettingsGroup"},
            scenes.FORM: {"DynamicListFormExtInfo.groupList"},
        }
        self.assertEqual({k: {f for f, v in scenes.FEATURES.items() if v[0] == k} for k in expected},
                         expected)
        for host, features in expected.items():
            self.assertEqual(rest.HOST_TAG[host], {"DynamicListAttribute": "Attribute",
                                                   "DynamicListTable": "Table",
                                                   "DynamicListForm": "Form"}[host])
            for feature in features:
                self.assertEqual(scene_plan()[feature]["hosts"], [host])

    def test_period_evidence_names_concrete_fixtures(self):
        labels, source = scenes.FALLBACK_DOMAINS["StandardPeriod"]
        files = [rest.ROOT / path for path in source.split() if path.endswith(".xml")]
        evidence = "".join(path.read_text(encoding="utf-8") for path in files)
        for label in labels:
            self.assertIn(f'StandardPeriodVariant">{label}<', evidence)

    def test_scene_domains_keep_installed_literals(self):
        before = rest.domains(None)
        literals = scenes.declare_domains(rest.domains(None))
        for name, (labels, source) in scenes.FALLBACK_DOMAINS.items():
            self.assertIn(name, literals)
            if name in before:
                # An installed or previously measured domain wins.
                self.assertEqual(literals[name], before[name], name)
                self.assertEqual(literals.sources[name], before.sources[name], name)
            else:
                self.assertEqual(literals[name], list(labels), name)
                self.assertEqual(literals.sources[name], source, name)
        # The collector's domains are built per call: declaring scene literals
        # must not change the dictionary another call returns.
        self.assertEqual(rest.domains(None), before)
        self.assertEqual(rest.domains(None).sources, before.sources)
        literals.declare("DynamicListKeyType", ["Installed"], "installed")
        self.assertEqual(scenes.declare_domains(literals)["DynamicListKeyType"], ["Installed"])
        self.assertEqual(scenes.declare_domains(literals).sources["DynamicListKeyType"], "installed")


class ProbeTests(unittest.TestCase):
    def setUp(self):
        self.cases = scene_cases()

    def test_every_feature_has_at_least_two_probes(self):
        counts = {}
        for case in self.cases:
            counts.setdefault(case.key, set()).add(case.label)
        self.assertEqual(set(counts), set(scenes.FEATURES))
        for feature, labels in counts.items():
            self.assertGreaterEqual(len(labels), 2, feature)
            self.assertEqual(labels, {c.label for c in self.cases if c.key == feature})

    def test_probe_differs_only_in_the_property(self):
        for case in self.cases:
            self.assertEqual(without_property(case.variant, case),
                             without_property(case.control, case), case.key)
            self.assertEqual(case.container, "Settings" if case.host == scenes.ATTRIBUTE else "")

    def test_booleans_try_both_literals(self):
        for feature in ("DynamicListExtInfo.autoFillAvailableFields",
                        "DynamicListExtInfo.autoSaveUserSettings",
                        "DynamicListExtInfo.customQuery",
                        "DynamicListExtInfo.dynamicDataRead",
                        "DynamicListExtInfo.getInvisibleFieldPresentations",
                        "DynamicListTableExtInfo.allowGettingCurrentRowURL",
                        "DynamicListTableExtInfo.allowRootChoice",
                        "DynamicListTableExtInfo.autoRefresh",
                        "DynamicListTableExtInfo.restoreCurrentRow",
                        "DynamicListTableExtInfo.showRoot"):
            values = {c.fragment for c in self.cases if c.key == feature}
            tag = scenes.FEATURES[feature][1]
            self.assertEqual(values, {f"<{tag}>true</{tag}>", f"<{tag}>false</{tag}>"}, feature)

    def test_integers_try_two_and_seven(self):
        periods = {c.fragment for c in self.cases
                   if c.key == "DynamicListTableExtInfo.autoRefreshPeriod"}
        self.assertEqual(periods, {"<AutoRefreshPeriod>2</AutoRefreshPeriod>",
                                   "<AutoRefreshPeriod>7</AutoRefreshPeriod>"})

    def test_enums_try_every_loaded_literal(self):
        literals = scenes.declare_domains(rest.domains(None))
        for feature, domain, tag in (
                ("DynamicListExtInfo.keyType", "DynamicListKeyType", "KeyType"),
                ("DynamicListTableExtInfo.choiceFoldersAndItems", "FoldersAndItemsUse",
                 "ChoiceFoldersAndItems"),
                ("DynamicListTableExtInfo.updateOnDataChange", "UpdateOnDataChange",
                 "UpdateOnDataChange")):
            labels = {c.label for c in self.cases if c.key == feature}
            self.assertEqual(labels, {"enum_" + v for v in literals[domain]}, feature)
            for case in (c for c in self.cases if c.key == feature):
                self.assertIn(f"<{tag}>{case.label[5:]}</{tag}>", case.variant)

    def test_period_tries_every_variant(self):
        cases = [c for c in self.cases if c.key == "DynamicListTableExtInfo.period"]
        self.assertEqual({c.label for c in cases}, {"enum_Custom", "enum_LastMonth"})
        for case in cases:
            value = case.label[5:]
            self.assertIn(f'<v8:variant xsi:type="v8:StandardPeriodVariant">{value}'
                          '</v8:variant>', case.variant)
        # `Custom` carries two different real dates, so both are stored.
        custom = next(c for c in cases if c.label == "enum_Custom")
        self.assertEqual(re.findall(r"<v8:(startDate|endDate)>([^<]+)<", custom.variant),
                         [("startDate", "2020-01-01T00:00:00"),
                          ("endDate", "2020-02-01T00:00:00")])
        # `LastMonth` derives its dates, so the probe supplies none at all.
        last = next(c for c in cases if c.label == "enum_LastMonth")
        self.assertNotIn("startDate", last.variant)
        self.assertNotIn("endDate", last.variant)

    def test_top_level_parent_is_a_design_time_reference_first(self):
        """A reference value is spelled the way the repository writes one."""
        cases = {c.label: c for c in self.cases
                 if c.key == "DynamicListTableExtInfo.topLevelParent"}
        self.assertEqual(set(cases), {"empty", "other"})
        for label, owner in (("empty", scenes.CATALOG), ("other", scenes.OTHER_CATALOG)):
            case = cases[label]
            self.assertEqual(case.evidence, "candidate")
            self.assertIn('xsi:type="xr:DesignTimeRef"', case.fragment)
            self.assertIn(f"Catalog.{owner}.EmptyRef", case.fragment)
            # The typed element, which the platform stored as a plain string,
            # stays as the one alternative.
            alternative, = case.alternatives
            self.assertIn('xsi:type="cfg:CatalogRef.', alternative.fragment)

    def test_query_texts_are_two_valid_queries(self):
        cases = [c for c in self.cases if c.key == "DynamicListExtInfo.queryText"]
        texts = {c.fragment for c in cases}
        self.assertEqual(len(texts), 2)
        for text in texts:
            self.assertIn("Catalog.FilterProbe", text)
            self.assertIn("<ManualQuery>true</ManualQuery>", next(
                c.variant for c in cases if c.fragment == text))

    def test_main_table_tries_two_catalogues(self):
        cases = [c for c in self.cases if c.key == "DynamicListExtInfo.mainTable"]
        self.assertEqual({c.fragment for c in cases},
                         {f"<MainTable>Catalog.{scenes.CATALOG}</MainTable>",
                          f"<MainTable>Catalog.{scenes.OTHER_CATALOG}</MainTable>"})
        # Both values are inserted, so neither repeats the control.
        for case in cases:
            self.assertNotIn("<MainTable", case.control)

    def test_structured_features_pair_a_removal_with_a_change(self):
        for feature, tag in (("DynamicListExtInfo.fields", "Field"),
                             ("DynamicListExtInfo.calculatedFields", "CalculatedField"),
                             ("DynamicListExtInfo.parameters", "Parameter")):
            cases = {c.label: c for c in self.cases if c.key == feature}
            self.assertEqual(set(cases), {"removed", "changed"}, feature)
            self.assertNotIn(f"<{tag}", cases["removed"].variant)
            self.assertIn(f"<{tag}", cases["removed"].control)
            self.assertIn(f"<{tag}", cases["changed"].control)
            # The changed element is not the one the control already holds.
            self.assertNotIn(cases["changed"].fragment, cases["changed"].control)

    def test_field_and_parameter_change_one_child(self):
        for tag, child, value in (("Field", "field", "Code"), ("Parameter", "value", "Probe")):
            with self.subTest(tag=tag):
                case = next(c for c in self.cases if c.tag == tag and c.label == "changed")
                before, after = (ET.fromstring(xml).find(".//{*}" + tag)
                                 for xml in (case.control, case.variant))
                changed = after.find("{*}" + child)
                self.assertEqual(changed.text, value)
                if tag == "Parameter":
                    self.assertEqual(changed.get(rest.XSI_TYPE), "xs:string")
                after.remove(changed)
                before.remove(before.find("{*}" + child))
                self.assertEqual(ET.tostring(before), ET.tostring(after))

    def test_candidates_carry_an_alternative(self):
        candidates = [c for c in self.cases if c.evidence == "candidate"]
        self.assertEqual({c.key for c in candidates},
                         {"DynamicListTableExtInfo.topLevelParent"})
        for case in candidates:
            self.assertEqual(len(case.alternatives), 1)
            alternative = case.alternatives[0]
            self.assertEqual(alternative.name, case.name)
            self.assertNotEqual(alternative.variant, case.variant)
            self.assertNotEqual(alternative.fragment, case.fragment)

    def test_case_names_are_unique(self):
        self.assertEqual(len({c.name for c in self.cases}), len(self.cases))

    def test_only_the_measured_element_carries_its_name(self):
        """The record locator matches the measured name, so it must be unique."""
        for host in (scenes.ATTRIBUTE, scenes.TABLE):
            case = next(c for c in self.cases if c.host == host)
            root = ET.fromstring(case.variant)
            hits = [x for x in root.iter() if x.get("name") == "ProbeTarget"]
            self.assertEqual(len(hits), 1, host)
            self.assertEqual(hits[0].tag.split("}")[-1], rest.HOST_TAG[host], host)
            # `record` walks the parsed body, not the text the fixture writes.
            body = rest.fo.parse_brace_ast(
                fake.dynamic_list_record(ET.fromstring(case.control), "instance"))
            _, node = rest.record(
                body, host, rest.target(ET.fromstring(case.control), host).get("id"))
            self.assertIsInstance(node, list, host)

    def test_attribute_probes_bind_a_table_without_fields(self):
        """A probe that changes the fields of a list must not name one in the table."""
        case = next(c for c in self.cases if c.host == scenes.ATTRIBUTE)
        table, = [x for x in ET.fromstring(case.variant).iter() if x.tag.split("}")[-1] == "Table"]
        self.assertEqual(table.get("name"), scenes.LIST_TABLE)
        self.assertEqual(table.findtext("{*}DataPath"), "ProbeTarget")
        self.assertIsNone(table.find("{*}RowPictureDataPath"))
        self.assertIsNone(table.find("{*}ChildItems"))
        # A table probe keeps the full table bound to its own attribute.
        case = next(c for c in self.cases if c.host == scenes.TABLE)
        table, = [x for x in ET.fromstring(case.variant).iter() if x.tag.split("}")[-1] == "Table"]
        self.assertEqual(table.get("name"), "ProbeTarget")
        self.assertEqual(table.findtext("{*}DataPath"), scenes.LIST_SOURCE)
        self.assertEqual(table.findtext("{*}RowPictureDataPath"),
                         scenes.LIST_SOURCE + ".DefaultPicture")
        columns = table.find("{*}ChildItems")
        self.assertIsNotNone(columns)
        self.assertEqual(len(columns), len(scenes.TABLE_COLUMNS))

    def test_reference_probes_name_form_items(self):
        """A name no item declares is stored as whatever element carries its id."""
        for case in (c for c in self.cases if c.tag in ("UserSettingsGroup", "GroupList")):
            root = ET.fromstring(case.variant)
            items = {x.get("name") for x in root.iter() if x.tag.split("}")[-1] == "UsualGroup"}
            self.assertEqual(items, {scenes.GROUP, scenes.OTHER_GROUP})
            name = re.search(r"<(?:UserSettingsGroup|GroupList)>([^<]*)<", case.variant).group(1)
            self.assertIn(name, items, case.key)
        # Both values differ from each other and from nothing else.
        for feature in ("DynamicListTableExtInfo.userSettingsGroup",
                        "DynamicListFormExtInfo.groupList"):
            values = {c.label: c.fragment for c in self.cases if c.key == feature}
            self.assertEqual(set(values), {"group", "other"}, feature)
            self.assertIn(scenes.GROUP, values["group"])
            self.assertIn(scenes.OTHER_GROUP, values["other"])


class MetadataTests(unittest.TestCase):
    def test_two_catalogues_are_declared(self):
        files = scenes.metadata("2.20")
        self.assertEqual(set(files), {f"Catalogs/{scenes.CATALOG}.xml",
                                      f"Catalogs/{scenes.OTHER_CATALOG}.xml"})
        for name, text in files.items():
            root = ET.fromstring(text.encode("utf-8"))
            self.assertEqual(root.get("version"), "2.20")
            catalog, = [x for x in root if x.tag.split("}")[-1] == "Catalog"]
            self.assertEqual(catalog.get("uuid"), scenes._uuid(name.split("/")[1][:-4]))
            properties = catalog.find("{*}Properties")
            self.assertEqual(properties.findtext("{*}Name"), name.split("/")[1][:-4])
            self.assertEqual(properties.findtext("{*}Hierarchical"), "true")
            attributes = [x.findtext("{*}Properties/{*}Name")
                          for x in catalog.find("{*}ChildObjects")]
            self.assertEqual(attributes, list(scenes.CATALOG_ATTRIBUTES))
            self.assertEqual(len(properties.findall("{*}StandardAttributes/{*}StandardAttribute")),
                             len(scenes.STANDARD_ATTRIBUTES))

    def test_write_metadata_adds_the_references(self):
        template = rest.ROOT / "tests/fixtures/file-infobase/default-button-xml"
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "src"
            src.mkdir()
            config = src / "Configuration.xml"
            config.write_text(template.joinpath("Configuration.xml").read_text(encoding="utf-8-sig"),
                              encoding="utf-8-sig")
            scenes.write_metadata(src, "2.20")
            self.assertTrue((src / f"Catalogs/{scenes.CATALOG}.xml").is_file())
            text = config.read_text(encoding="utf-8-sig")
            self.assertIn(f"<Catalog>{scenes.CATALOG}</Catalog><Catalog>{scenes.OTHER_CATALOG}"
                          "</Catalog>", text)
            with self.assertRaisesRegex(ValueError, "unexpected probe configuration"):
                scenes.write_metadata(src, "2.20")


class RunTests(unittest.TestCase):
    """A whole scene run and build against the process fixture."""

    BUILD = "8.5.4.9999"

    def test_scene_sources_are_recorded_only_for_scenes(self):
        path = Path(scenes.__file__)
        self.assertNotIn(path.name, rest.sources())
        self.assertEqual(rest.sources(scenes.SCENE)[path.name], rest.fo.sha256_file(path))

    def test_run_and_build(self):
        script = Path(__file__).with_name("fake_form_ibcmd.py").resolve()
        with tempfile.TemporaryDirectory(prefix="scene test ") as tmp:
            root = Path(tmp)
            exe = root / self.BUILD / "bin/ibcmd.exe"
            exe.parent.mkdir(parents=True)
            exe.write_text("")
            work = root / "work"
            spec = f"{self.BUILD}:2.22"
            args = ["--work", str(work), "--min-free-gb", "0", "--ibcmd-root", str(root)]

            def session(*_):
                obj = rest.Native(rest.replace(rest.profile(spec, root), ibcmd_path=sys.executable),
                                  work, 0, 30)
                obj.executable = [sys.executable, str(script)]
                obj.scene = scenes.SCENE
                return obj

            with patch.object(rest, "open_session", session):
                rest.main(["run", *args, "--platforms", spec, "--scene", scenes.SCENE])
            rest.main(["build", "--work", str(work)])

            report = rest.read(work / f"form-oracle-rest-{self.BUILD}.json")
            platform, = report["platforms"]
            self.assertTrue(platform["pathBase"].startswith("Scene dynamic-list."))
            records = {r["feature"]: r for r in platform["records"] if "feature" in r}
            self.assertEqual(set(records), set(scenes.FEATURES))
            for feature, record in records.items():
                self.assertEqual(record["hostKind"], scenes.FEATURES[feature][0], feature)
                self.assertIn(record["status"],
                              ("measured_bag", "region", "measured_container",
                               "no_storage_change", "shape_unproven"), feature)
            self.assertTrue((work / f"slim-{self.BUILD}.json").is_file())
            self.assertTrue((work / "manifest.json").is_file())
            manifest = rest.read(work / "manifest.json")
            self.assertEqual(manifest["scene"], scenes.SCENE)
            self.assertIn("DynamicListKeyType", manifest["enumSources"])
            self.assertIn("StandardPeriod", manifest["enumSources"])
            for hashes in (manifest["sources"], report["provenance"], report["builder"]):
                self.assertEqual(hashes["form_oracle_scenes.py"], rest.fo.sha256_file(Path(scenes.__file__)))
            # The built report carries the number -> property table, from the
            # measured keys alone.
            self.assertEqual(platform["bagKeyFeatures"]["DynamicListTable"][f"[{fake.TABLE_BAG_SLOT}].5"],
                             "DynamicListTableExtInfo.autoRefresh")
            self.assertEqual(platform["bagKeyFeatures"]["DynamicListTable"][f"[{fake.TABLE_BAG_SLOT}].16"],
                             "DynamicListTableExtInfo.userSettingsGroup")
            # The archived case keeps `bags`, so a rebuild reads the bags from
            # the stored bodies without another native process.
            rows, _, _ = rest.reconstruct(work / self.BUILD)
            archived = [d for row in rows
                        if row.get("feature") == "DynamicListTableExtInfo.autoRefresh"
                        for d in row.get("bagDiffs", [])]
            self.assertTrue(archived)
            self.assertTrue(all(d["bagStart"] == fake.TABLE_BAG_SLOT for d in archived))

    def test_scene_collection_refuses_verify(self):
        with tempfile.TemporaryDirectory(prefix="scene test ") as tmp:
            work = Path(tmp) / "work"
            work.mkdir()
            (work / rest.MARKER).write_bytes(rest.SIGNATURE)
            rest.save(work / "manifest.json", dict(scene=scenes.SCENE))
            with self.assertRaisesRegex(ValueError, "a scene collection supports"):
                rest.main(["verify", "--work", str(work), "--ibcmd-root", str(work)])


class ExportTests(unittest.TestCase):
    """The exported value is read inside the element that carries it."""

    def test_rewritten_value_in_the_settings_container_is_normalized(self):
        case = next(c for c in scene_cases()
                    if c.key == "DynamicListExtInfo.autoFillAvailableFields" and c.label == "true")
        rewritten = case.variant.replace("<AutoFillAvailableFields>true</AutoFillAvailableFields>",
                                         "<AutoFillAvailableFields>false</AutoFillAvailableFields>")
        self.assertNotEqual(rewritten, case.variant)

        def body(xml):
            return fake.dynamic_list_record(ET.fromstring(xml), "instance")

        row = rest.measure(case,
                           dict(raw_body=body(case.control), exported_xml=case.control),
                           dict(raw_body=body(case.variant), exported_xml=rewritten), None)
        # A value the writer rewrote must be reported, not silently accepted.
        # The supplied value lives inside the container: read from the form root
        # it would be empty and the rewrite would go unnoticed.
        self.assertEqual(row["normalized"], {"true": "false"})
        self.assertIn(row["status"], ("measured", "region"))


class BagTests(unittest.TestCase):
    """The settings of a dynamic list are a property bag, not a fixed layout."""

    @staticmethod
    def pair(case):
        """The control and the probe body the fixture writes for one case."""
        return (dict(raw_body=fake.dynamic_list_record(ET.fromstring(case.control), "instance"),
                     exported_xml=case.control),
                dict(raw_body=fake.dynamic_list_record(ET.fromstring(case.variant), "instance"),
                     exported_xml=case.variant))

    def measure(self, case):
        control, variant = self.pair(case)
        return rest.measure(case, control, variant, None)

    def test_named_bag_leading_member_is_positional(self):
        changes, bags = rest.bag_diff(["0", "0"], ["1", "0"])
        self.assertEqual(changes, [dict(path="[0]", control="0", probe="1")])
        self.assertEqual(bags, [])

    def test_inline_alignment_and_tail_coordinates(self):
        parse = rest.fo.parse_brace_ast
        with self.assertRaises(rest.Uncertain):
            rest.bag_diff(parse('{0,5,{"B",0}}'), parse('{1,5,{"B",0}}'))
        changes, bags = rest.bag_diff(parse('{x,1,5,{"B",0},a,b}'),
                                      parse('{y,2,5,{"B",0},6,{"N",1},a,z,b}'))
        self.assertEqual([d["bagKey"] for d in bags], ["6"])
        prefix, tail = changes
        self.assertEqual(prefix["path"], "[0]")
        self.assertEqual((tail["start"], tail["slide"]), (5, [5, 5]))

    def test_document_presence_order_tails_and_unresolved_wires(self):
        def document(xml):
            return [rest.fo.BraceString("S"), rest.fo.BraceString(base64.b64encode(xml).decode())]

        def compare(a, b):
            return rest.bag_change("", 1, "Doc", a, b)

        value = document(b"<R><a/><b/></R>")
        for a, b, missing in (("<absent>", value, "control"), (value, "<absent>", "probe")):
            with self.subTest(missing=missing):
                change = compare(a, b)
                self.assertNotIn(value[1].value, json.dumps(change))
                self.assertIsNone(change["header"][missing])
                self.assertIsNone(change["elements"][0][missing])
                self.assertEqual(change["elements"][0]["path"], "R")
        for xml in (b"<R><b/><a/></R>", b"<R><a/>y<b/></R>"):
            with self.subTest(xml=xml):
                change = compare(value, document(xml))
                self.assertEqual(change["kind"], "bagDocument")
                self.assertTrue(change["elements"])
                self.assertNotIn(value[1].value, json.dumps(change))
        for other in (document(b"<bad>"), document(b"<R><a/><b/></R> "),
                      rest.fo.parse_brace_ast('{"#",id,{#base64:!}}')):
            with self.subTest(other=other), self.assertRaises(rest.Uncertain):
                compare(value, other)
        with self.assertRaises(rest.Uncertain):
            compare("<absent>", [rest.fo.BraceString("L"), value])

        case = rest.Case("Form.test", "Form", "String", "Test", "changed", "<Test>A</Test>",
                         "<Form/>", "<Form><Test>A</Test></Form>", bags=True)
        control = dict(raw_body="{r,{{1,5," + rest.wire(value) + ",x}}}", exported_xml=case.control)
        # The region holds the document as a member: its bytes become a digest
        # and the elements that differ are published as structures.
        variant = dict(raw_body="{r,{{1,5," + rest.wire(document(b"<R><b/></R>")) + ",x,y}}}",
                       exported_xml=case.variant)
        summary = rest.summarize([rest.measure(case, control, variant, None)])
        self.assertNotIn(value[1].value, json.dumps(summary))
        self.assertNotIn("#base64:", json.dumps(summary))
        self.assertEqual(summary["status"], "measured_container")
        self.assertIn("sha256:", summary["containerControl"])
        document_change, = summary["documents"]
        self.assertEqual(document_change["label"], "changed")
        self.assertTrue(document_change["elements"])
        # A document the collector cannot read keeps the pair uncertain.
        variant = dict(raw_body="{r,{{1,5," + rest.wire(document(b"<broken>")) + ",x,y}}}",
                       exported_xml=case.variant)
        summary = rest.summarize([rest.measure(case, control, variant, None)])
        self.assertNotIn(value[1].value, json.dumps(summary))
        self.assertEqual(summary["status"], "ambiguous")

    def test_removal_is_not_export_loss(self):
        for case in scene_cases():
            if case.label == "removed":
                row = self.measure(case)
                self.assertTrue(row["bagDiffs"])
                self.assertNotIn("exportOmitted", row)
                self.assertNotIn("noRoundTrip", rest.summarize([row]))
        case = next(c for c in scene_cases() if c.tag == "Field" and c.label == "changed")
        control, variant = self.pair(case)
        variant["exported_xml"] = next(c.variant for c in scene_cases() if c.tag == "Field" and c.label == "removed")
        self.assertTrue(rest.summarize([rest.measure(case, control, variant, None)])["noRoundTrip"])

    def test_bag_summary_defaults_normalization_and_build_comparison(self):
        rows = [self.measure(c) for c in scene_cases() if c.tag == "ChoiceFoldersAndItems"]
        default = next(r for r in rows if not r.get("bagDiffs"))
        changed = next(r for r in rows if r.get("bagDiffs"))
        summary = rest.summarize(rows)
        self.assertEqual((summary["status"], summary["summary"]), ("measured_bag", "measured_bag"))
        self.assertEqual(summary["enumMap"]["Items"], summary["bagControlByKey"])
        normalized = dict(changed, normalized={"a": "b"})
        compact = rest.slim_record(rest.summarize([default, normalized]))
        self.assertEqual(compact["status"], "normalized")
        self.assertEqual(compact["normalizedBagDiffs"], {changed["label"]: changed["bagDiffs"]})
        summary["features"] = {summary["feature"]: "owner"}
        other = dict(summary, probes={}, status="shape_unproven")
        rest.classify_omissions([dict(records=[summary]), dict(records=[other])])
        self.assertEqual(other["status"], "absent_in_build")

    def test_distinct_bag_starts_have_distinct_coordinates(self):
        row = next(self.measure(c) for c in scene_cases() if c.tag == "AutoRefresh" and c.label == "true")
        edit, = row["bagDiffs"]
        row["bagDiffs"].append(dict(edit, bagStart=edit["bagStart"] + 3))
        summary = rest.summarize([row])
        keys = {f"[{d['bagStart']}].5" for d in row["bagDiffs"]}
        self.assertEqual(set(summary["bagPaths"]), keys)
        self.assertEqual(set(summary["bagKeyFeatures"]), keys)

    def test_inserted_pair_is_one_added_key(self):
        case = next(c for c in scene_cases()
                    if c.key == "DynamicListExtInfo.autoSaveUserSettings" and c.label == "false")
        row = self.measure(case)
        self.assertEqual(row["status"], "measured")
        # A positional reading would report a region that covers every pair
        # after the insertion; the bag reports the inserted key alone.
        self.assertFalse(row["diffs"])
        change, = row["bagDiffs"]
        self.assertEqual(change["kind"], "bag")
        self.assertEqual(change["bagKey"], "AutoSaveUserSettings")
        self.assertEqual(change["bagStart"], 1)
        self.assertEqual(change["control"], "<absent>")
        # The fixture stores one portable projection per property of the form.
        self.assertTrue(change["probe"].startswith('{"S","'), change["probe"])
        self.assertIn("AutoSaveUserSettings", change["probe"])
        self.assertIn("(AutoSaveUserSettings false)", change["probe"])
        self.assertEqual(change["bagPath"], f"[{fake.ATTRIBUTE_BAG_SLOT}]")
        summary = rest.summarize([row])
        self.assertEqual(summary["status"], "measured_bag")
        key, = summary["bagPaths"]
        self.assertEqual(key, change["bagPath"] + "[1].AutoSaveUserSettings")
        self.assertEqual(summary["slotPaths"], [])
        self.assertEqual(summary["bagControlByKey"][key], "<absent>")
        self.assertEqual(summary["bagValuesByKey"][key]["false"], change)

    def test_changed_calculated_field_is_the_changed_element(self):
        case = next(c for c in scene_cases()
                    if c.key == "DynamicListExtInfo.calculatedFields" and c.label == "changed")
        row = self.measure(case)
        self.assertEqual(row["status"], "measured")
        change, = row["bagDiffs"]
        self.assertEqual(change["kind"], "bagDocument")
        self.assertEqual(change["bagKey"], "ServerState")
        header = dict(length=5, hex="41c1efbbbf")
        self.assertEqual(change["header"], dict(control=header, probe=header))
        element, = change["elements"]
        self.assertEqual(element["path"],
                         "UniversalListServerOnlyState.CalculatedField.expression[1]")
        for side, text in (("control", "SortKey"), ("probe", "Description")):
            self.assertEqual(element[side]["tag"].split("}")[-1], "expression")
            self.assertEqual(element[side]["text"].strip(), text)
        # Never the document text or the base64 that carries it.
        published = json.dumps(row["bagDiffs"])
        self.assertNotIn("#base64:", published)
        self.assertNotIn("<UniversalListServerOnlyState", published)
        summary = rest.summarize([row])
        self.assertEqual(summary["status"], "measured_bag")
        key, = summary["bagPaths"]
        self.assertTrue(key.endswith(".ServerState"), key)
        self.assertNotIn("#base64:", json.dumps(summary))

    def test_removed_field_is_an_element_of_the_document(self):
        case = next(c for c in scene_cases()
                    if c.key == "DynamicListExtInfo.calculatedFields" and c.label == "removed")
        change, = self.measure(case)["bagDiffs"]
        element, = change["elements"]
        self.assertEqual(element["path"], "UniversalListServerOnlyState.CalculatedField")
        self.assertIsNone(element["probe"])
        self.assertEqual(element["control"]["tag"].split("}")[-1], "CalculatedField")

    def test_a_framed_document_reports_its_header(self):
        """`Filter` and its siblings hold the document behind a base64 token."""
        def value(document, header=b"\x41\xc1"):
            raw = header + document.encode("utf-8") + b"  "
            return rest.fo.parse_brace_ast(
                '{"#",02023637-7868-4a5f-8576-835a76e0c9ba,{#base64:%s}}'
                % base64.b64encode(raw).decode())

        change = rest.bag_change("[14]", 1, "Filter",
                                 value("<Filter><Item>1</Item></Filter>"),
                                 value("<Filter><Item>2</Item></Filter>", b"\x41\xc2"))
        self.assertEqual(change["kind"], "bagDocument")
        self.assertEqual(change["bagKey"], "Filter")
        self.assertEqual(change["bagStart"], 1)
        # Bytes the collector does not decode stay a header, never a guess.
        self.assertEqual(change["header"], {"control": {"length": 2, "hex": "41c1"},
                                            "probe": {"length": 2, "hex": "41c2"}})
        element, = change["elements"]
        self.assertEqual(element["path"], "Filter.Item")
        self.assertEqual(element["control"]["text"], "1")
        self.assertEqual(element["probe"]["text"], "2")

    # --- the two layouts the platform writes ------------------------------

    def test_named_bag_counts_from_member_one(self):
        """The attribute's settings are `{0,<count>,"Name",<value>,…}`."""
        case = next(c for c in scene_cases() if c.host == scenes.ATTRIBUTE)
        body = rest.fo.parse_brace_ast(
            fake.dynamic_list_record(ET.fromstring(case.control), "instance"))
        identifier = rest.target(ET.fromstring(case.control), scenes.ATTRIBUTE).get("id")
        _, node = rest.record(body, scenes.ATTRIBUTE, identifier)
        self.assertEqual(len(node), fake.ATTRIBUTE_BAG_SLOT + 1)
        pairs = rest.named_bag(node[fake.ATTRIBUTE_BAG_SLOT])
        self.assertIsNotNone(pairs)
        self.assertEqual(node[fake.ATTRIBUTE_BAG_SLOT][0], "0")
        self.assertEqual(node[fake.ATTRIBUTE_BAG_SLOT][1], str(len(pairs)))
        self.assertEqual(len(node[fake.ATTRIBUTE_BAG_SLOT]), 2 + 2 * len(pairs))
        self.assertTrue(all(isinstance(name, rest.fo.BraceString) for name, _ in pairs))

    def test_table_bag_is_a_count_at_member_fifty_four(self):
        """The table's record goes on behind an inline numbered bag."""
        case = next(c for c in scene_cases()
                    if c.host == scenes.TABLE and c.key == "DynamicListTableExtInfo.autoRefresh")
        body = rest.fo.parse_brace_ast(
            fake.dynamic_list_record(ET.fromstring(case.control), "instance"))
        identifier = rest.target(ET.fromstring(case.control), scenes.TABLE).get("id")
        _, node = rest.record(body, scenes.TABLE, identifier)
        # The control names ten list properties, so the count is ten and the
        # record goes on at 75, exactly as the platform wrote it.
        self.assertEqual(node[fake.TABLE_BAG_SLOT], "10")
        tail = fake.TABLE_BAG_SLOT + 1 + 2 * 10
        self.assertEqual(tail, 75)
        self.assertEqual(len(node), tail + 1)
        self.assertEqual(node[tail], rest.fo.parse_brace_ast("{0,1,0}"))
        keys = [int(node[fake.TABLE_BAG_SLOT + 1 + 2 * index]) for index in range(10)]
        self.assertEqual(keys, [5, 6, 7, 8, 9, 10, 11, 12, 14, 20])
        # A property the platform keeps in a fixed slot is not a bag pair.
        self.assertNotIn(19, keys)

    def test_changed_value_of_a_numbered_bag_is_its_key(self):
        case = next(c for c in scene_cases()
                    if c.key == "DynamicListTableExtInfo.autoRefresh" and c.label == "true")
        row = self.measure(case)
        self.assertEqual(row["status"], "measured")
        self.assertFalse(row["diffs"])
        change, = row["bagDiffs"]
        self.assertEqual(change["kind"], "bag")
        self.assertEqual(change["bagPath"], "")
        self.assertEqual(change["bagStart"], fake.TABLE_BAG_SLOT)
        self.assertEqual(change["bagKey"], "5")
        self.assertEqual(change["control"], '{"B",0}')
        self.assertEqual(change["probe"], '{"B",1}')
        summary = rest.summarize([row])
        self.assertEqual(summary["status"], "measured_bag")
        key = f"[{fake.TABLE_BAG_SLOT}].5"
        self.assertEqual(summary["bagPaths"], [key])
        self.assertEqual(summary["bagKeyFeatures"], {key: "DynamicListTableExtInfo.autoRefresh"})

    def test_added_pair_of_a_numbered_bag_is_one_added_key(self):
        case = next(c for c in scene_cases()
                    if c.key == "DynamicListTableExtInfo.userSettingsGroup" and c.label == "other")
        row = self.measure(case)
        self.assertEqual(row["status"], "measured")
        self.assertFalse(row["diffs"])
        change, = row["bagDiffs"]
        self.assertEqual(change["bagStart"], fake.TABLE_BAG_SLOT)
        self.assertEqual(change["bagKey"], "16")
        self.assertEqual(change["control"], "<absent>")
        self.assertEqual(change["probe"], '{"N",28}')

    def test_a_change_behind_a_bag_keeps_its_own_place(self):
        """The record goes on behind the bag: a grown bag does not shift it."""
        def body(pairs, tail):
            members = ["55", "1", '"ProbeTarget"']
            members += ["{0}" if index % 2 else "0"
                        for index in range(fake.TABLE_BAG_SLOT - len(members))]
            members += fake.numbered_bag(pairs) + [tail]
            return rest.fo.parse_brace_ast("{" + ",".join(members) + "}")

        control = body([(5, '{"B",0}'), (6, '{"N",60}')], "{0,1,0}")
        probe = body([(5, '{"B",0}'), (6, '{"N",60}'), (16, '{"N",28}')], "{0,2,0}")
        positional, bags = rest.bag_diff(control, probe)
        # The tail is compared at its own place, not at the index the new pair
        # pushed it to in the probe.
        self.assertEqual([d["path"] for d in positional],
                         [f"[{fake.TABLE_BAG_SLOT + 1 + 2 * 2}][1]"])
        self.assertEqual(positional[0]["probe"], "2")
        added, = bags
        self.assertEqual(added["bagKey"], "16")

    def test_two_bags_for_one_change_are_uncertain(self):
        control = rest.fo.parse_brace_ast('{1,1,{"B",0},1,1,{"B",0}}')
        probe = rest.fo.parse_brace_ast('{1,1,{"B",1},1,1,{"B",1}}')
        with self.assertRaisesRegex(rest.Uncertain, "more than one property bag"):
            rest.bag_diff(control, probe)

    def test_a_list_that_only_looks_like_a_bag_is_not_one(self):
        # The keys of a numbered bag ascend; a descending pair is no bag.
        control = rest.fo.parse_brace_ast('{2,5,{"B",0},4,{"B",0}}')
        probe = rest.fo.parse_brace_ast('{2,5,{"B",1},4,{"B",0}}')
        positional, bags = rest.bag_diff(control, probe)
        self.assertEqual(bags, [])
        self.assertEqual([d["path"] for d in positional], ["[2][1]"])
        # A named bag needs a quoted name; a number is not one.
        self.assertIsNone(rest.named_bag(rest.fo.parse_brace_ast('{0,1,5,{"B",0}}')))
        # A value must be typed; a bare number is not.
        self.assertIsNone(rest.named_bag(rest.fo.parse_brace_ast('{0,1,"Name",5}')))
        self.assertEqual(rest.bag_starts(rest.fo.parse_brace_ast('{2,5,"B",4,{"B",0}}')), {})


class Stage1Tests(unittest.TestCase):
    def test_stage1_plan_is_unchanged(self):
        self.assertEqual(stage1_digest(), EXPECTED_STAGE1_DIGEST)

    def test_scene_plan_leaves_stage1_cases_alone(self):
        plan = scene_plan()
        stage1 = [c for c in rest.generate(rest.inventory(), STAGE1_VERSION, rest.domains(None))]
        self.assertFalse({c.key for c in stage1} & set(scenes.FEATURES))
        self.assertEqual({key for key in plan if key.startswith("DynamicList")} - set(scenes.FEATURES),
                         {"DynamicListExtInfo.listSettings"})


if __name__ == "__main__":
    unittest.main()
