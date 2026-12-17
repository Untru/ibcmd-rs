import hashlib
import io
import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from argparse import Namespace
from contextlib import redirect_stdout
from unittest.mock import Mock, patch
import xml.etree.ElementTree as ET
import edt_matrix as matrix
from edt_matrix import MD, FORM, model, observe, regressions
from edt_applicability import analyse, classify, extension_roles, measured_examples, record_measured_xml
from check_extension_transitions import schema
from measure_edt import (compare, execute, mutations, missing_combinations, eligible, asset_controls, measure,
                         resource_controls, prerequisite)


class Applicability(unittest.TestCase):
    def test_candidates_retain_measured_register_and_child_ownership(self):
        register = "AccumulationRegister.AccumulationRegister.registerType"
        child = "Document.TabularSection.name"
        index = {
            ("AccumulationRegister", "AccumulationRegister", "RegisterType"): (register, {"Turnovers"}),
            ("Document", "TabularSection", "Name"): (child, set()),
        }
        sources = measured_examples("8.3.27.2214/extension", index, "2.20")
        unmarked = "InformationRegister.Dimension.indexing=Index"
        missing = {register, register + "=Turnovers", child, unmarked}
        rows = {r["key"]: r for r in classify(set(), missing, sources)["candidates"]}
        for key in (register, register + "=Turnovers", child):
            self.assertEqual(rows[key]["roles"], {"adopted": rows[key]["source"]})
        self.assertEqual(rows[unmarked]["roles"], {})

    def test_measured_register_precedes_unconfirmed_form_probes(self):
        register = "InformationRegister.Dimension.indexing"
        form = "Form.Button.shape"
        missing = {register + "=Index", register + "=IndexWithAdditionalOrder",
                   form, form + "=Oval", form + "=Auto"}
        result = classify({register}, missing, {register + "=Index": {"source": "keys.md", "roles": {}}})
        self.assertEqual(result["observed"]["properties"], [register])
        self.assertEqual(result["needs_example"]["values"], [register + "=Index"])
        self.assertEqual(result["unknown"]["properties"], [form])
        self.assertIn(form + "=Oval", result["unknown"]["values"])
        self.assertEqual([r["action"] for r in result["candidates"]], ["add_example", "verify", "verify"])
        self.assertEqual(result["candidates"][0]["source"], "keys.md")
        self.assertFalse(measured_examples("8.5.1.1150/extension", {}, "2.21"))
        self.assertFalse(measured_examples("8.3.27.2214/configuration", {}, "2.20"))

    def test_child_ownership_is_independent_and_values_can_overlap(self):
        field = "InformationRegister.Dimension.indexing"
        index = {("InformationRegister", "Dimension", "Indexing"): (field, {"Index"})}
        root = ET.fromstring(f"""<MetaDataObject xmlns="{MD}" version="2.20">
            <InformationRegister uuid="r">
              <Properties><ObjectBelonging>Adopted</ObjectBelonging></Properties>
              <ChildObjects>
                <Dimension uuid="a"><Properties><Indexing>Index</Indexing></Properties></Dimension>
                <Dimension uuid="b"><Properties><ObjectBelonging>Adopted</ObjectBelonging>
                  <Indexing>Index</Indexing></Properties></Dimension>
              </ChildObjects>
            </InformationRegister></MetaDataObject>""")
        observed = {field, field + "=Index"}
        roles, _ = extension_roles([root], index, "2.20", observed, observed)
        for role in ("own", "adopted"):
            self.assertEqual(roles[role]["properties"], [field])
            self.assertEqual(roles[role]["values"], [field + "=Index"])
        sources = {}
        record_measured_xml(sources, root, index, "2.20", "register.xml")
        for row in classify(set(), observed, sources)["candidates"]:
            self.assertEqual(row["roles"], {"own": "register.xml", "adopted": "register.xml"})
        with self.assertRaisesRegex(ValueError, "differs from the report"):
            extension_roles([root], index, "2.20", {field}, observed)

    def test_root_rule_excludes_only_own_configuration(self):
        field = "Configuration.Configuration.name"
        index = {("Configuration", "Configuration", "Name"): (field, set())}
        xml = f"""<MetaDataObject xmlns="{MD}" version="2.20">
           <Configuration uuid="cfg"><Properties>{{}}<Name>A</Name></Properties></Configuration>
           </MetaDataObject>"""
        adopted = ET.fromstring(xml.format("<ObjectBelonging>Adopted</ObjectBelonging>"))
        roles, exclusions = extension_roles([adopted], index, "2.20", {field}, {field})
        self.assertEqual(roles["adopted"]["properties"], [field])
        self.assertEqual(exclusions["own"]["properties"], [field])
        self.assertTrue(exclusions["own"]["source"])
        with self.assertRaisesRegex(ValueError, "own extension root"):
            extension_roles([ET.fromstring(xml.format(""))], index, "2.20", {field}, {field})

    def test_read_report_preserves_counts_and_rejects_equal_count_regression(self):
        build, edition = "8.5.1.1150", "2.21"
        key = "Form.Table.visible"
        row = dict(record="property", format=edition, key=key, owner="Form",
                   element="Table", designer="Visible", values={"true": 1})
        digest = hashlib.sha256()
        matrix.profile([row], build, edition, digest)
        config, extension = build + "/configuration", build + "/extension"
        data = dict(edition=edition, properties=[1, 1], with_edt_source=[0, 0],
                    enum_values=[0, 0], boolean_candidates=[1, 2], unresolved_domains=[],
                    missing=[key + "=false"])
        report = dict(model=digest.hexdigest(), xml_only={config: data.copy(), extension: data.copy()})
        baseline = dict(model=report["model"], cases={k: [key, key + "=true"] for k in report["xml_only"]})
        with TemporaryDirectory() as temp, patch.object(matrix, "CORPUS", Path(temp)), \
                patch.object(matrix, "BUILDS", {build: edition}), patch.object(matrix, "REGISTRY") as registry, \
                patch.object(matrix, "SNAPSHOT") as snapshot:
            registry.read_text.return_value = json.dumps(row)
            snapshot.read_text.return_value = json.dumps(baseline)
            folder = Path(temp) / build / "extensions/test/native"
            folder.mkdir(parents=True)
            (folder / "Form.xml").write_text(
                f'<Form xmlns="{FORM}" version="{edition}"><Table><Visible>true</Visible></Table></Form>',
                encoding="utf-8")
            result = analyse(report)["groups"][extension]
            self.assertEqual(result["boolean_candidates"], data["boolean_candidates"])
            self.assertEqual(result["direct_metadata"]["unattributed"]["properties"], [key])
            report["xml_only"][config]["missing"] = [key + "=true"]
            with self.assertRaisesRegex(ValueError, "lost 1 witnesses"):
                analyse(report)
            report["xml_only"][config]["missing"] = ["unknown.property"]
            with self.assertRaisesRegex(ValueError, "unknown inventory key"):
                analyse(report)


class Inventory(unittest.TestCase):
    def test_file_route_uses_the_measured_build_for_import_and_export(self):
        for build in ("8.3.27.2214", "8.5.1.1150"):
            with self.subTest(build=build), TemporaryDirectory() as root, \
                    patch("measure_edt.subprocess.run", return_value=Mock(returncode=0)) as run, \
                    patch("measure_edt.read_tree", return_value={}):
                args = Namespace(temp=Path(root), exe=Path("ibcmd-rs"))
                result = execute(args, build, "file", {})
                self.assertEqual(result["cleanup"][-1], "removed")
                self.assertEqual(list(Path(root).iterdir()), [])
                commands = [call.args[0] for call in run.call_args_list]
                self.assertEqual([cmd[3] for cmd in commands], ["import", "export"])
                for cmd in commands:
                    self.assertIn("--platform", cmd)
                    self.assertEqual(cmd[cmd.index("--platform") + 1], build)

    def test_resource_owners_and_namespaces(self):
        for build, edition in (("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")):
            trees = dict(resource_controls(build))
            self.assertEqual(len(trees), 22)
            for name, tree in trees.items():
                if parent := prerequisite(name):
                    self.assertIn(parent, trees)
                    self.assertNotEqual(tree, trees[parent])
                for key, xml in tree.items():
                    if key.endswith(".xml"):
                        ET.fromstring(xml)
            for trial, path, owner, element, field, ns in [
                ("picture-false", "CommonPictures/CovTemplate/Ext/Picture.xml", "ExtPicture", "Picture", "Abs", "8.3/xcf/readable"),
                ("style-border", "StyleItems/CovTemplate.xml", "StyleItem", "Value", "style", "8.1/data/ui"),
                ("command-true", "Subsystems/CovNavigation/Ext/CommandInterface.xml",
                 "CommandInterface", "Visibility", "Common", "8.3/xcf/readable"),
            ]:
                xml = trees[trial][path]
                index = {(owner, element, field): ("key", set())}
                self.assertEqual(observe(ET.fromstring(xml), index, edition), {"key"})
                self.assertFalse(observe(ET.fromstring(xml.replace(ns.encode(), b"other")), index, edition))

    def test_strict_single_probe_with_implicit_parent(self):
        report, exe = Mock(), Mock()
        report.open.return_value = io.StringIO()
        exe.read_bytes.return_value = b"test"
        args = Namespace(report=report, exe=exe, workers=1, routes=["cf"], group="probes",
                         fields=["Form.Table.readOnly"], only=["Form.Table.readOnly=true"],
                         controls_only=False, prefix=None, pairs=False, strict=True)
        with patch("measure_edt.execute", return_value={"status": "exact"}) as execute, \
                redirect_stdout(io.StringIO()):
            measure(args)
        self.assertEqual(execute.call_count, 6)

    def test_prerequisites(self):
        for key, parent in [("Form.Table.readOnly=true", "empty-Table"),
                            ("dcs-area-template", "template-bodies"),
                            ("typed-child-Document-Attribute-string", "child-Document-Attribute")]:
            rows = {key: {"status": "exact"}}
            self.assertFalse(eligible(key, rows))
            rows[parent] = {"status": "refused"}
            self.assertFalse(eligible(key, rows))
            rows[parent]["status"] = "exact"
            self.assertTrue(eligible(key, rows))

    def test_asset_controls(self):
        for build in ("8.3.27.2214", "8.5.1.1150"):
            assets = dict(asset_controls(build))
            selected = {"dcs-profile-filter", "dcs-profile-query-union-link", "dcs-profile-area-template",
                        "sheet-picture", "sheet-cells", "sheet-format", "sheet-named-picture",
                        "sheet-empty-range", "sheet-formats-by-position", "report-schema"}
            if build == "8.5.1.1150":
                selected.update("dcs-profile-" + key for key in
                                ("link-expressions", "link-parameter", "output-parameters", "parameter-scalar-types"))
            self.assertEqual(selected, {k for k in assets if k.startswith(("dcs-profile-", "sheet-", "report-schema"))})
            report = assets.pop("report-schema")
            self.assertIn("Reports/CovTemplate/Templates/MainSchema.xml", report)
            self.assertIn("Reports/CovTemplate/Templates/MainSchema/Ext/Template.xml", report)
            self.assertNotIn("Reports/CovTemplate/Templates/MainSchema.xml", assets.pop("report-control"))
            self.assertIn("dcs-area-template", assets)
            self.assertGreaterEqual(len(assets), 13)
            base = assets["template-bodies"]
            for tree in list(assets.values())[1:]:
                self.assertEqual(tree.keys(), base.keys())
                self.assertEqual(sum(tree[k] != base[k] for k in tree), 1)
        xml = ('<DataCompositionSchema xmlns="http://v8.1c.ru/8.1/data-composition-system/schema">'
               '<valueType><Type xmlns="http://v8.1c.ru/8.1/data/core">xs:string</Type></valueType>'
               '</DataCompositionSchema>')
        index = {("DataCompositionSchema", "valueType", "Type"): ("key", set())}
        self.assertEqual(observe(ET.fromstring(xml), index, "2.20"), {"key"})

    def test_full_tree_comparison(self):
        tree = {"M.xml": b"abc"}
        for other in ({}, {"M.xml": b"abc "}, {**tree, "new": b"data"}):
            self.assertEqual(compare(tree, other)["status"], "different")
        with_info = {**tree, "ConfigDumpInfo.xml": b"generated"}
        result = compare(tree, with_info)
        self.assertTrue(result["generated_dump_info"])
        self.assertEqual(result["status"], "exact")
        self.assertEqual(compare(with_info, tree)["status"], "different")

    def test_pairs_need_a_passing_control_and_distinct_fields(self):
        data = f'<Form xmlns="{FORM}" version="2.20"><Table><A>Off</A><B>Off</B></Table></Form>'.encode()
        index = {("Form", "Table", name): (name, {"On", "Off", "Auto"}) for name in "AB"}
        def generate(status):
            return list(mutations({"s": {"Form.xml": data}}, {"s": {"status": status}},
                                  index, "2.20", True))
        self.assertEqual(generate("refused"), [])
        cases = generate("exact")
        self.assertEqual(len(cases), 8)
        self.assertEqual(sum(len(spec["targets"]) == 2 for spec, _ in cases), 4)
        fields = {name: ("Form.xml", pos, "Off", ["Off", "On", "Auto"])
                  for pos, name in enumerate("AB")}
        tested = {tuple(spec["targets"]) for spec, _ in cases}
        self.assertFalse(missing_combinations(fields, ["A", "B"], tested, True))
        tested.remove(("A=Auto", "B=On"))
        self.assertEqual(missing_combinations(fields, ["A", "B"], tested, True), {("A=Auto", "B=On")})
        with self.assertRaises(ValueError):
            missing_combinations(fields, ["Absent"], tested, True)
        for spec, tree in cases:
            self.assertLessEqual(set(spec["targets"]), observe(ET.fromstring(tree["Form.xml"]), index, "2.20"))

    def setUp(self):
        self.rows = [
            dict(record="enum", name="Mode", literals=["Off", "On", "New"],
                 literals_with_since={"New": "8.5.1"}),
            dict(record="property", format="2.20", key="Register.Dimension.mode",
                 owner="Register", element="Dimension", designer="Mode", enum="Mode"),
            dict(record="property", format="2.20", key="Form.Table.visible",
                 owner="Form", element="Table", designer="Visible", values={"true": 1}),
        ]
        self.index, self.inventory = model(self.rows, "8.3.27.2214", "2.20")

    def test_context(self):
        xml = f'<MetaDataObject xmlns="{MD}" version="2.20"><Register><ChildObjects><Dimension><Properties><Mode>On</Mode></Properties></Dimension></ChildObjects></Register></MetaDataObject>'
        seen = lambda text: observe(ET.fromstring(text), self.index, "2.20")
        self.assertEqual(seen(xml), {"Register.Dimension.mode", "Register.Dimension.mode=On"})
        for wrong in (xml.replace("Register", "Catalog"), xml.replace(MD, "other"),
                      xml.replace("Dimension", "Resource"), xml.replace("2.20", "2.21")):
            self.assertFalse(seen(wrong))
        self.assertNotIn("Register.Dimension.mode=New", self.inventory)
        self.assertEqual(seen(f'<Form xmlns="{FORM}" version="2.20"><Table><Visible>false</Visible></Table></Form>'),
                         {"Form.Table.visible", "Form.Table.visible=false"})
        self.assertIn("Form.Table.visible=true", self.inventory)
        self.assertIn("Register.Dimension.mode=New", model(self.rows, "8.5.1.1150", "2.20")[1])

    def test_regressions(self):
        baseline = {"model": "a", "cases": {"extension": ["a", "b"]}}
        newer = {"model": "a", "cases": {"extension": ["a", "b", "c"]}}
        self.assertFalse(regressions(baseline, newer))
        newer["cases"]["extension"].remove("a")
        self.assertTrue(regressions(baseline, newer))
        newer["model"] = "b"
        self.assertTrue(regressions(baseline, newer)[0].startswith("model"))

    def test_qualifier(self):
        prop = dict(record="property", format="2.20", key="Register.StringQualifiers.length",
                    owner="Register", element="StringQualifiers", designer="Length")
        index, _ = model([prop], "8.3.27.2214", "2.20")
        xml = f'<MetaDataObject xmlns="{MD}" version="2.20" xmlns:v8="http://v8.1c.ru/8.1/data/core"><Register><Properties><Type><v8:StringQualifiers><v8:Length>30</v8:Length></v8:StringQualifiers></Type></Properties></Register></MetaDataObject>'
        self.assertEqual(observe(ET.fromstring(xml), index, "2.20"), {prop["key"]})
        self.assertFalse(observe(ET.fromstring(xml.replace("data/core", "wrong")), index, "2.20"))

    def test_embedded_vocabularies(self):
        for owner, ns, element, field in [
            ("Rights", "8.2/roles", "right", "value"),
            ("DataCompositionSchema", "8.1/data-composition-system/schema", "dataSet", "query"),
            ("document", "8.2/data/spreadsheet", "columns", "size"),
            ("CommandInterface", "8.3/xcf/extrnprops", "Command", "Placement"),
        ]:
            xml = f'<{owner} xmlns="http://v8.1c.ru/{ns}"><{element}><{field}>1</{field}></{element}></{owner}>'
            index = {(owner, element, field): ("key", set())}
            self.assertEqual(observe(ET.fromstring(xml), index, "2.20"), {"key"})
            self.assertFalse(observe(ET.fromstring(xml.replace(ns, "wrong")), index, "2.20"))
            self.assertFalse(observe(ET.fromstring(xml.replace(" xmlns", ' version="2.21" xmlns')), index, "2.20"))

    def test_schema_type_binding(self):
        xml = b'''<root xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
          xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema">
          <v8:Type xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config">cfg:CatalogRef.Cov_Own</v8:Type>
          <label xsi:type="xs:string">Default</label></root>'''
        original = schema(io.BytesIO(xml))
        self.assertNotEqual(original, schema(io.BytesIO(xml.replace(b'XMLSchema"', b'Wrong"'))))
        changed = xml.replace(b'xmlns:xs=', b'xmlns:text=').replace(b'xs:string', b'text:string')
        self.assertEqual(original, schema(io.BytesIO(changed)))
        for mutation in (xml.replace(b">Default<", b"> Default <"),
                         xml.replace(b"</label>", b"</label>extra"),
                         xml.replace(b">Default<", b"> <")):
            with self.subTest(mutation=mutation):
                self.assertNotEqual(original, schema(io.BytesIO(mutation)))
        indented = xml.replace(b"</label>", b"</label>\n\t")
        self.assertEqual(original, schema(io.BytesIO(indented)))
        self.assertNotEqual(schema(io.BytesIO(xml.replace(b">Default<", b"> <"))),
                            schema(io.BytesIO(xml.replace(b">Default<", b"><"))))
        self.assertNotEqual(original, schema(io.BytesIO(xml.replace(b"</label>", b"</label>&#160;"))))
        spaced = xml.replace(b"<root ", b'<root xml:space="preserve" ')
        self.assertNotEqual(schema(io.BytesIO(spaced)),
                            schema(io.BytesIO(spaced.replace(b"</label>", b"</label> "))))
