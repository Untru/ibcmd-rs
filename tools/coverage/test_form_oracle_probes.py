#!/usr/bin/env python3
"""Tests of the probes, settings and cells of the form scenes."""

from __future__ import annotations

import base64
import json
import sys
import tempfile
from types import SimpleNamespace
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import form_oracle as fo  # noqa: E402
import form_oracle_rest as rest  # noqa: E402
import form_oracle_scenes_forms as scenes  # noqa: E402
import form_oracle_settings as settings_scene  # noqa: E402
import form_oracle_cells as cells_scene  # noqa: E402


class TestSceneProbes(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        plan = scenes.plan(rest.inventory(), "all")
        domains = scenes.declare_domains(rest.domains(), "all")
        cls.cases = scenes.cases(plan, "2.20", domains, "all")

    def family(self, key):
        return [c for c in self.cases if c.key == key]

    def test_command_type(self):
        cases = self.family("FormCommandInterfaceItem.type")
        self.assertEqual({c.label for c in cases}, {"enum_Added", "enum_Auto"})
        rows = []
        for c in cases:
            added = c.label == "enum_Added"
            other = "<Type>Auto</Type>" if added else "<Type>Added</Type>"
            self.assertEqual(c.control, c.variant.replace(c.fragment, other))
            rows.append(rest.measure(c, self.panel(c.control, int(not added)),
                                     self.panel(c.variant, int(added)), None))
        summary = rest.summarize(rows)
        self.assertEqual(summary["status"], "measured")
        self.assertEqual(summary["enumMap"], {"Auto": {"[3][0]": "0"}, "Added": {"[3][0]": "1"}})
        rows[0]["diffs"][0]["probe"] = "2"
        self.assertEqual(rest.summarize(rows)["status"], "ambiguous")

    @staticmethod
    def panel(xml, wire):
        return dict(raw_body=f"{{4,{{root}},module,{{{wire}}}}}", exported_xml=xml)

    def test_command_visibility(self):
        rows = []
        for c in self.family("FormCommandInterfaceItem.userVisible"):
            default = "<DefaultVisible>false</DefaultVisible>"
            self.assertIn(default + "</Item>", c.control)
            self.assertIn(default + f"<Visible><xr:Common>{c.label}</xr:Common></Visible>", c.variant)
            control = self.panel(c.control, 1)
            variant = control if c.label == "true" else self.panel(c.variant, 0)
            rows.append(rest.measure(c, control, variant, None))
        summary = rest.summarize(rows)
        self.assertEqual(summary["status"], "measured")
        self.assertEqual(summary["observedDefaults"], ["true"])

    def test_owned_command(self):
        for scene in ("commands", "all"):
            files = {Path("Configuration.xml"): "<ChildObjects></ChildObjects>"}
            with (patch.object(Path, "exists", return_value=False), patch.object(Path, "mkdir"),
                  patch.object(Path, "read_text", lambda path, **kw: files[path]),
                  patch.object(Path, "write_text", lambda path, xml, **kw: files.update({path: xml}))):
                scenes.write_metadata(Path(), "2.20", scene)
            self.assertIn("<Catalog>OwnedProbe</Catalog>", files[Path("Configuration.xml")])
            catalog = ET.fromstring(files[Path("Catalogs/OwnedProbe.xml")])
            owner = catalog.find(".//{*}Owners/{*}Item")
            self.assertEqual((owner.get(rest.XSI_TYPE), owner.text), ("xr:MDObjectRef", "Catalog.FilterProbe"))
            self.assertIsNotNone(catalog.find(".//{*}StandardAttributes/*[@name='Owner']"))
        for c in self.family("FormCommandInterfaceItem.commandParameter"):
            command = "<Command>Catalog.OwnedProbe.StandardCommand.OpenByValue</Command><Type>Added</Type>"
            self.assertIn(command, c.control)
            self.assertIn(command + f"<Attribute>{c.label}</Attribute>", c.variant)
            self.assertEqual(c.variant.count("cfg:CatalogRef.FilterProbe"), 2)

    def test_value_items(self):
        guards = set()
        for prop in ("checkState", "presentation"):
            cases = self.family("ValueListItem." + prop)
            self.assertEqual({c.host for c in cases}, {"InputField", "MobileCommandBarForm"})
            for c in cases:
                guards.add(rest.guard_key(c.key, c.host))
                if prop == "presentation":
                    self.assertEqual(c.fragment, f"<xr:Presentation>{c.label}</xr:Presentation>")
                    self.assertIn(rest.localized(c.label), c.alternatives[0].fragment)
                else:
                    self.assertEqual(c.fragment, f"<xr:CheckState>{c.label}</xr:CheckState>")
                field = c.host == "InputField"
                container = "ChoiceList/Item" if field else "MobileDeviceCommandBarContent/Item"
                for probe in (c, *c.alternatives):
                    self.assertEqual(probe.container, container)
                    for xml in (probe.control, probe.variant):
                        item = rest.host_node(rest.target(ET.fromstring(xml), c.host), probe.container)
                        self.assertEqual([x.tag.split("}")[-1] for x in item],
                                         ["Presentation", "CheckState", "Value"])
                        if field:
                            self.assertIn("<v8:Type>xs:string</v8:Type>", xml)
                            self.assertIn('<xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation/>'
                                          '<Value xsi:type="xs:string">A</Value></xr:Value>', xml)
        self.assertEqual(len(guards), 4)

    def test_version_and_empty_presentation_are_not_bag_keys(self):
        case = self.family("AccountTypeValue.value")[0]

        def item(xml, value):
            identifier = rest.target(ET.fromstring(xml), case.host).get("id")
            body = '{4,{root,{' + identifier + ',"ProbeTarget",{1,1,' + value + ',a,b,{1,0}}}}}'
            return dict(raw_body=body, exported_xml=xml)

        row = rest.measure(case, item(case.control, '{"U"}'), item(case.variant, '{"#",a,1}'), None)
        self.assertNotIn("bagDiffs", row)
        self.assertEqual(rest.summarize([row])["containerSlot"], "[2][2]")
        self.assertIsNone(rest.named_bag(fo.parse_brace_ast('{0,1,"",{"N",1}}')))

    def test_declared_place_checks_every_change(self):
        plan = scenes.plan(rest.inventory(), "commands")
        case = self.family("FormCommandInterfaceItem.command")[0]

        def panel(xml, command, other):
            body = "{4,{root},0,0,0,0,{0,1,{3,0,{" + command + ",uuid}}}," + other + "}"
            return dict(raw_body=body, exported_xml=xml)

        control = panel(case.control, "1", "0")
        row = rest.measure(case, control, panel(case.variant, "2", "0"), None)
        record, = rest.assemble({}, [row], plan, "commands")["records"]
        self.assertEqual(record["status"], "measured_container")
        self.assertEqual(record["place"], ["[6][2][2]"])
        self.assertEqual(record["slotPaths"], ["[6][2][2][0]"])
        bad = rest.measure(case, control, panel(case.variant, "2", "1"), None)
        record, = rest.assemble({}, [bad], plan, "commands")["records"]
        self.assertEqual(record["status"], "ambiguous")
        self.assertIn("[7]", record["reason"])
        row["attempts"] = [rest.attempt_details(bad), rest.attempt_details(row)]
        record, = rest.assemble({}, [row], plan, "commands")["records"]
        self.assertEqual(record["status"], "ambiguous")

        plan = scenes.plan(rest.inventory(), "values")
        case = self.family("Form.conditionalAppearance")[0]
        control = dict(raw_body="{4,{root},0,{4,1,{attr},0,0,old}}", exported_xml=case.control)
        probe = dict(raw_body="{4,{root},0,{4,1,{attr},0,1,item,new}}", exported_xml=case.variant)
        row = rest.measure(case, control, probe, None)
        record, = rest.assemble({}, [row], plan, "values")["records"]
        self.assertEqual(record["place"], ["[3][4]"])
        self.assertEqual(record["containerControl"], "{0,old}")
        self.assertEqual(record["probes"][case.label]["diffs"][0]["path"], "[3]")
        probe["raw_body"] = "{4,{root},0,{4,1,{changed},0,1,item,new}}"
        bad = rest.measure(case, control, probe, None)
        record, = rest.assemble({}, [bad], plan, "values")["records"]
        self.assertEqual(record["status"], "ambiguous")

    def test_a_document_in_a_region_is_published_decoded(self):
        """The conditional appearance stores its settings XML as a bare member."""
        plan = scenes.plan(rest.inventory(), "values")
        case = self.family("Form.conditionalAppearance")[0]

        def document(value):
            raw = b"\x41\xc1" + f"<Settings><A>{value}</A></Settings>".encode() + b"  "
            return "{#base64:" + base64.b64encode(raw).decode() + "}"

        control = dict(raw_body="{4,{root},0,{4,1,{attr},0,0," + document("A") + "}}",
                       exported_xml=case.control)
        probe = dict(raw_body="{4,{root},0,{4,1,{attr},0,1,item," + document("B") + "}}",
                     exported_xml=case.variant)
        row = rest.measure(case, control, probe, None)
        record, = rest.assemble({}, [row], plan, "values")["records"]
        self.assertEqual(record["status"], "measured_container")
        published = json.dumps(record)
        self.assertNotIn("#base64:", published)
        self.assertNotIn("<Settings", published)
        self.assertIn("sha256:", record["containerControl"])
        self.assertIn("sha256:", record["containerValues"][case.label])
        document_change, = record["documents"]
        self.assertEqual(document_change["label"], case.label)
        self.assertEqual(document_change["header"], {
            "control": {"length": 2, "hex": "41c1"}, "probe": {"length": 2, "hex": "41c1"}})
        element, = document_change["elements"]
        self.assertEqual(element["path"], "Settings.A")
        self.assertEqual((element["control"]["text"], element["probe"]["text"]), ("A", "B"))

    def test_a_document_compared_by_position_is_published_decoded(self):
        """Two documents of one shape differ in the token that carries them."""
        plan = scenes.plan(rest.inventory(), "values")
        case = self.family("Form.conditionalAppearance")[0]

        def document(value):
            raw = b"\x41\xc1" + f"<Settings><A>{value}</A></Settings>".encode() + b"  "
            return "{#base64:" + base64.b64encode(raw).decode() + "}"

        control = dict(raw_body="{4,{root},0,{4,1,{attr},a," + document("A") + ",b}}",
                       exported_xml=case.control)
        probe = dict(raw_body="{4,{root},0,{4,1,{attr},a," + document("B") + ",b}}",
                     exported_xml=case.variant)
        row = rest.measure(case, control, probe, None)
        record, = rest.assemble({}, [row], plan, "values")["records"]
        published = json.dumps(record)
        self.assertNotIn("#base64:", published)
        self.assertNotIn("<Settings", published)
        slot, = record["slotPaths"]
        self.assertIn("sha256:", record["controlWireByPath"][slot])
        self.assertIn("sha256:", record["wireValuesByPath"][slot][case.label])
        document_change, = record["documents"]
        self.assertEqual(document_change["label"], case.label)
        self.assertEqual(document_change["header"], {
            "control": {"length": 2, "hex": "41c1"}, "probe": {"length": 2, "hex": "41c1"}})
        element, = document_change["elements"]
        self.assertEqual(element["path"], "Settings.A")
        self.assertEqual((element["control"]["text"], element["probe"]["text"]), ("A", "B"))

    def test_a_region_that_adds_a_document_publishes_its_elements(self):
        """A control with no document: the elements arrive on one side only."""
        case = self.family("Form.conditionalAppearance")[0]
        raw = b"\x41\xc1" + b"<Settings><A>A</A></Settings>" + b"  "
        control = dict(raw_body="{4,{root},0,{4,1,{attr},0,0,{}}}", exported_xml=case.control)
        probe = dict(raw_body="{4,{root},0,{4,1,{attr},0,1,item,{#base64:"
                              + base64.b64encode(raw).decode() + "}}}",
                     exported_xml=case.variant)
        row = rest.measure(case, control, probe, None)
        published = json.dumps(row)
        self.assertNotIn("#base64:", published)
        self.assertNotIn("<Settings", published)
        document_change, = row["documents"]
        self.assertEqual(document_change["header"], {
            "control": None, "probe": {"length": 2, "hex": "41c1"}})
        element, = document_change["elements"]
        self.assertEqual(element["path"], "Settings")
        self.assertIsNone(element["control"])
        self.assertEqual(element["probe"]["tag"].split("}")[-1], "Settings")

    def test_mobile_check_state_accepted_and_dropped(self):
        rows = []
        for case in self.family("ValueListItem.checkState"):
            if case.host == "MobileCommandBarForm":
                control = dict(raw_body='{4,{{0,1,"",{"N",1}}}}', exported_xml=case.control)
                trials = [rest.measure(c, control, control, None) for c in (case, *case.alternatives)]
                row = trials[-1]
                rest.finish_shape(row, [rest.attempt_details(t) for t in trials], False)
                rows.append(row)
        record = rest.summarize(rows)
        self.assertEqual(record["status"], "no_storage_change")
        self.assertEqual(record["reason"], "accepted, not stored in this host")
        rows[0]["attempts"][0]["status"] = "refused"
        self.assertNotEqual(rest.summarize(rows).get("reason"), record["reason"])


class TestSettingsScene(unittest.TestCase):
    """The `settings` scene: a button parameter, an addition source, attribute
    settings and the parts of a dynamic list's `ListSettings`."""

    UUID = "9f1c5a7e-1d2b-4c3d-8e4f-5a6b7c8d9e0f"

    @classmethod
    def setUpClass(cls):
        cls.plan = scenes.plan(rest.inventory(), "settings")
        cls.domains = scenes.declare_domains(rest.domains(), "settings")
        cls.cases = scenes.cases(cls.plan, "2.20", cls.domains, "settings")

    def case(self, key, host, label):
        return next(c for c in self.cases if (c.key, c.host, c.label) == (key, host, label))

    @staticmethod
    def identifier(case):
        return rest.target(ET.fromstring(case.variant), case.host).get("id")

    def published(self, case, control, variant):
        """One measured row through the tool's own classification to its record."""
        row = rest.measure(case, dict(control, exported_xml=case.control),
                           dict(variant, exported_xml=case.variant), None)
        platform = rest.assemble({}, [row], self.plan, "settings")
        record, = platform["records"]
        return row, record, platform

    @staticmethod
    def body(record):
        return dict(raw_body="{4,{root," + record + "},module,{1}}")

    def button_record(self, case, value):
        name = self.identifier(case)
        return ('{37,{' + name + ',' + self.UUID + '},"ProbeTarget",'
                + ",".join(["0"] * 30) + "," + value + "}")

    def test_button_parameter(self):
        cases = [c for c in self.cases if c.key == "Button.parameter"]
        self.assertEqual({c.label for c in cases}, {"mdo", "type"})
        values = {"mdo": ('{"#",fc01b5df-97fe-449b-83d4-218a090e681e,' + self.UUID + '}',
                          '{"#",fc01b5df-97fe-449b-83d4-218a090e681e,<uuid>}'),
                  "type": ('{"#",f5c65050-3bbb-11d5-b988-0050bae0a95d,{"Pattern",{"#",591f3533-f6b9-5b87-aeac-7960e211d52d}}}',
                           '{"#",f5c65050-3bbb-11d5-b988-0050bae0a95d,{"Pattern",{"#",591f3533-f6b9-5b87-aeac-7960e211d52d}}}')}
        for case in cases:
            self.assertNotIn("<Parameter", case.control)
            self.assertIn("<CommandName>Form.Command.RunProbe</CommandName>" + case.fragment, case.variant)
            control = self.body(self.button_record(case, '{"U"}'))
            stored, published = values[case.label]
            _, record, _ = self.published(case, control, self.body(self.button_record(case, stored)))
            self.assertEqual(record["status"], "measured_container")
            self.assertEqual(record["place"], ["[33]"])
            self.assertEqual(record["containerSlot"], "[33]")
            self.assertEqual(record["containerControl"], '{"U"}')
            # The object uuid is the one the import assigns: the shape of the
            # value stays, the uuid of one run does not.
            self.assertEqual(record["containerValues"][case.label], published)
        mdo = self.case("Button.parameter", "Button", "mdo")
        self.assertIn('<Parameter xsi:type="xr:MDObjectRef">Catalog.', mdo.fragment)
        type_case = self.case("Button.parameter", "Button", "type")
        self.assertIn('<v8:Type>cfg:CatalogRef.', type_case.fragment)
        self.assertEqual(type_case.evidence, "candidate")

    def addition_record(self, case, value):
        name = self.identifier(case)
        return ('{37,{' + name + ',' + self.UUID + '},"ProbeTarget",'
                + ",".join(["0"] * 16) + "," + value + ",0}")

    def test_addition_source(self):
        kinds = ("SearchStringAddition", "ViewStatusAddition", "SearchControlAddition")
        codes = {"SearchStringAddition": "0", "ViewStatusAddition": "1",
                 "SearchControlAddition": "2"}
        tables = {"ListTarget": "1", "SecondTarget": "11"}
        cases = [c for c in self.cases if c.key == "Addition.source"]
        self.assertEqual([c.host for c in cases], [kind for kind in kinds for _ in tables])
        for case in cases:
            kind, table = case.host, case.label
            self.assertEqual(case.fragment, f"<AdditionSource><Item>{table}</Item>"
                                            f"<Type>{settings_scene.ADDITIONS[kind]}</Type></AdditionSource>")
            self.assertNotIn("AdditionSource", case.control)
            # A free-standing addition: a child of the form, next to the tables.
            root = ET.fromstring(case.variant)
            node = rest.target(root, kind)
            parent = next(owner for owner in root.iter() if node in list(owner))
            self.assertEqual(parent.tag.split("}")[-1], "ChildItems")
            control = self.body(self.addition_record(case, "{-1,-1}"))
            stored = self.body(self.addition_record(case, "{" + tables[table] + "," + codes[kind] + "}"))
            _, record, _ = self.published(case, control, stored)
            self.assertEqual(record["status"], "measured_container")
            self.assertEqual(record["place"], ["[19]"])
            self.assertEqual(record["containerSlot"], "[19]")
            self.assertEqual(record["slotPaths"], ["[19][0]", "[19][1]"])
            self.assertEqual(record["controlWireByPath"], {"[19][0]": "-1", "[19][1]": "-1"})
            # The two tables of the form prove the first cell, the three kinds
            # the second one.
            self.assertEqual(record["wireValuesByPath"]["[19][0]"], {table: tables[table]})
            self.assertEqual(record["wireValuesByPath"]["[19][1]"], {table: codes[kind]})

    def attribute_record(self, case, bag):
        name = self.identifier(case)
        head = ["9", "{" + name + "}", "0", '"ProbeTarget"', "{1,0}",
                '{"Pattern",{"#",e603103e-a318-4edc-a014-b1c6cf94d49f}}',
                "{0}", "{0}", "{0,0}", "{0,0}", "0", "0", "0", "0"]
        return "{" + ",".join(head + [bag]) + "}"

    def test_attribute_settings(self):
        keys = {"ChartExtInfo.chart": "Chart",
                "GanttChartExtInfo.ganttChart": "GanttChart",
                "DendrogramExtInfo.dendrogram": "Dendrogram",
                "PlannerExtInfo.plannerSettings": "Planner",
                "GeographicalSchemaExtInfo.geographicalSchema": "GeographicalMap",
                "GraphicalSchemeExtInfo.graphicalScheme": "Flowchart",
                "SpreadsheetDocumentExtInfo.spreadsheetData": "Moxel"}
        types = {"Chart": "3543ef08-3316-4f7e-9447-0cd0a1cbf1d5",
                 "GanttChart": "3a6e63bf-16aa-42eb-b48c-2fff9670ad2f",
                 "Dendrogram": "2957f638-fc52-4bbb-9bd5-614550730ca6",
                 "Planner": "43dc7f37-5b1d-42a7-8f28-f545080d0255",
                 "GeographicalMap": "95de81b0-81c3-4936-9dbb-6400e5c90378",
                 "Flowchart": "4af83795-fc2a-48cd-9bea-ce665789a62c",
                 "Moxel": "e603103e-a318-4edc-a014-b1c6cf94d49f"}
        for key, bag_key in keys.items():
            cases = {c.label: c for c in self.cases if c.key == key}
            self.assertEqual(set(cases), {"first", "second"})
            first, second = cases["first"], cases["second"]
            self.assertNotIn("<Settings", first.control)
            self.assertEqual(first.fragment, settings_scene.contents("2.20")[key][0])
            self.assertTrue(first.fragment.startswith("<Settings ")
                            and first.fragment.endswith("</Settings>"))
            self.assertIn('xsi:type="', first.fragment)
            self.assertIn("xmlns:", first.fragment)
            # The second variant is the accepted fragment with one value changed.
            left, right = first.fragment.split("<"), second.fragment.split("<")
            self.assertEqual(len(left), len(right), key + ": same elements")
            self.assertEqual(len([a for a, b in zip(left, right) if a != b]), 1, key)
            rows = []
            for case, value in ((first, 11), (second, 12)):
                control = self.body(self.attribute_record(case, "{0,0}"))
                stored = self.body(self.attribute_record(
                    case, '{0,1,"%s",{"#",%s,{%d}}}' % (bag_key, types[bag_key], value)))
                rows.append(rest.measure(case, dict(control, exported_xml=case.control),
                                         dict(stored, exported_xml=case.variant), None))
            platform = rest.assemble({}, rows, self.plan, "settings")
            record, = platform["records"]
            self.assertEqual(record["status"], "measured_bag")
            self.assertEqual(record["place"], ["[14]"])
            self.assertEqual(record["bagPaths"], ["[14][1]." + bag_key])
            self.assertEqual(platform["bagKeyFeatures"],
                             {settings_scene.ATTRIBUTES[key]: {"[14][1]." + bag_key: key}})
            for other in ([], [dict(rows[1], bagDiffs=rows[0]["bagDiffs"])],
                          [dict(rows[1], status="refused", message="bad", reasonClass="other")]):
                failed = rest.assemble({}, [rows[0], *other], self.plan, "settings")
                self.assertEqual(failed["records"][0]["status"], "unproven")
                self.assertFalse(failed["bagKeyFeatures"])
            if bag_key == "GeographicalMap":
                self.assertIn('scale="true" left="75"', first.fragment)
                self.assertIn('scale="true" left="60"', second.fragment)

    #: The standard pairs of a dynamic list's bag; the control the platform
    #: stores for a list that holds only the standard `ListSettings` parts.
    STANDARD = (
        ('"QueryText",{"S",""}'),
        ('"MainTable",{"#",fc01b5df-97fe-449b-83d4-218a090e681e,' + UUID + '}'),
        ('"MainTableCategory",{"N",1}'),
        ('"KeyType",{"N",0}'),
        ('"KeyFields",{"#",51e7a0d2-530b-11d4-b98a-008048da3034,{0}}'),
        ('"DynamicalDataSelection",{"B",0}'),
        ('"AutoFillAvailableFields",{"B",1}'),
        ('"ManualQuery",{"B",0}'),
        ('"AutoSaveUserSettings",{"B",1}'),
        ('"GetInvisibleFieldPresentations",{"B",1}'),
        ('"ServerState",{"S",""}'),
        ('"DataParameters",{"#",6217eee1-6289-49d2-9315-d87888cd2d62,{0}}'),
        # The field map's own pair: the writer takes its name from the
        # configuration, so the count is what this control fixes.
        ('"FieldMap",{"N",0}'),
    )

    def list_record(self, case, extra):
        pairs = list(self.STANDARD) + list(extra)
        bag = "{0,%d,%s}" % (len(pairs), ",".join(pairs))
        return self.body(self.attribute_record(case, bag))

    #: The seven entries a bare `<ListSettings/>` makes the platform write.
    SEVEN = ('"Filter",{"#",f6841c6b-6c71-4c82-ae9e-d08b49db326c,{#base64:77u/PEludGVybmFsLz4=}}',
             '"Order",{"#",11743ff3-2db3-4cfc-9404-90ed8209437f,{#base64:77u/PEludGVybmFsLz4=}}',
             '"Appearance",{"#",93de27ad-a2d8-4b10-a82b-483c9b0648fe,{#base64:77u/PEludGVybmFsLz4=}}',
             '"GroupSelectedSettingId",{"S","11111111-2222-3333-4444-555555555551"}',
             '"GroupSelectedSettingViewMode",{"N",0}',
             '"Group",{"#",e2e2f2e9-e309-4212-9c70-3ab32dd93b4d,{#base64:77u/PEludGVybmFsLz4=}}',
             '"GroupSelectedSettingPresentation",{"#",87024738-fc2a-4436-ada1-df79d395c424,'
             '{1,"en","Summary"}}')
    KEYS7 = ["Filter", "Order", "Appearance", "Group", "GroupSelectedSettingId",
             "GroupSelectedSettingViewMode", "GroupSelectedSettingPresentation"]

    @staticmethod
    def list_parts(xml):
        """The `ListSettings` children of a form, by local name."""
        node = next(node for node in ET.fromstring(xml).iter()
                    if node.tag.split("}")[-1] == "ListSettings")
        return {child.tag.split("}")[-1]: ET.tostring(child) for child in node}

    def test_list_settings(self):
        #: The one entry a part with content is expected to add.
        documents = {"Filter": '"Filter",{"#",f6841c6b-6c71-4c82-ae9e-d08b49db326c,'
                                '{#base64:77u/PEludGVybmFsLz4=}}',
                     "Order": '"Order",{"#",11743ff3-2db3-4cfc-9404-90ed8209437f,'
                              '{#base64:77u/PEludGVybmFsLz4=}}',
                     "Appearance": '"Appearance",{"#",93de27ad-a2d8-4b10-a82b-483c9b0648fe,'
                                   '{#base64:77u/PEludGVybmFsLz4=}}'}
        expected = settings_scene.LIST_KEYS
        cases = {c.label: c for c in self.cases if c.key == "DynamicListExtInfo.listSettings"}
        self.assertEqual(set(cases), {label for label, *_ in settings_scene.LIST_PROBES}
                         | {settings_scene.LIST_EMPTY})
        for label, case in cases.items():
            # The control spells the standard parts and nothing else.
            control_parts = self.list_parts(case.control)
            self.assertEqual(sorted(control_parts),
                             ["conditionalAppearance", "filter", "itemsUserSettingID",
                              "itemsViewMode", "order"])
            self.assertNotIn("<dcsset:item ", case.control)
            self.assertIn(settings_scene.FILTER_ID, case.control)
            self.assertIn(case.fragment, case.variant)
            self.assertNotIn(case.fragment, case.control)
            if label == "itemsPresentation":
                # Without its type the import refuses the whole form.
                self.assertIn('xsi:type="v8:LocalStringType"', case.fragment)
            if label == settings_scene.LIST_EMPTY:
                # A bare <ListSettings/> writes all seven entries.
                self.assertEqual(self.list_parts(case.variant), {})
                extra, paths = self.SEVEN, sorted("[14][1]." + key for key in self.KEYS7)
            else:
                # Exactly one part differs, so each key gets its own cause.
                variant_parts = self.list_parts(case.variant)
                changed = [name for name in set(control_parts) | set(variant_parts)
                           if control_parts.get(name) != variant_parts.get(name)]
                self.assertEqual(len(changed), 1, label)
                if label == "itemsUserSettingID":
                    # Measured: the id alone, with the view mode Normal, stores
                    # nothing, so the body equals the control.
                    control = self.list_record(case, ())
                    _, record, _ = self.published(case, control, control)
                    self.assertEqual(record["status"], "no_storage_change", label)
                    continue
                keys = expected[label]
                if label == "itemsPresentation":
                    self.assertEqual(keys, settings_scene.GROUP_KEYS)
                extra = tuple(documents.get(key, '"%s",{"N",1}' % key) for key in keys)
                paths = ["[14][1]." + key for key in keys]
            control = self.list_record(case, ())
            _, record, platform = self.published(case, control, self.list_record(case, extra))
            if label == settings_scene.LIST_EMPTY:
                self.assertEqual(record["status"], "unproven")
                self.assertEqual(sorted(map(rest.bag_key, record["probes"][label]["bagDiffs"])), paths)
                self.assertEqual(rest.slim_record(record)["emptyListKeys"], sorted(self.KEYS7))
                self.assertFalse(platform["bagKeyFeatures"])
                continue
            self.assertEqual(record["status"], "measured_bag", label)
            self.assertEqual(record["place"], ["[14]"])
            self.assertEqual(record["bagPaths"], sorted(paths), label)
            self.assertEqual(platform["bagKeyFeatures"],
                             {"DynamicListAttribute":
                              {path: "DynamicListExtInfo.listSettings" for path in paths}})
            # A stored settings document is published by its shape, never by
            # its bytes.
            for change in record["bagValuesByKey"].values():
                self.assertNotIn("base64", str(change[label]))

    def test_list_rejects_unrelated_missing_and_extra_keys(self):
        case = next(c for c in self.cases if c.label == "filterAlpha")
        control = self.list_record(case, ())
        unrelated = '"Unrelated",{"N",1}'
        for extra in ((), (unrelated,), (self.SEVEN[0], unrelated)):
            _, record, platform = self.published(case, control, self.list_record(case, extra))
            self.assertEqual(record["status"], "ambiguous")
            self.assertFalse(platform["bagKeyFeatures"])

    def test_accounts(self):
        plan = scenes.plan(rest.inventory(), "all")
        accounts = {}
        for row in plan.values():
            accounts[row["account"]] = accounts.get(row["account"], 0) + 1
        self.assertEqual(accounts, {"phase0": 587, "supplement": 181, "scene": 84,
                                    "not_stored": 43, "derived": 2, "no_xml": 3,
                                    "not_probed": 10, "stage1": 9})
        # The 326 features of the stage 1 remainder keep their total: the ten
        # of this scene and the eleven of the cells scene move between accounts,
        # they do not leave the set.
        self.assertEqual(sum(1 for row in plan.values() if row["group"] != "phase0"), 326)
        self.assertEqual({key for key, row in plan.items() if row.get("scene") == "settings"},
                         set(settings_scene.FEATURES))
        self.assertEqual({key for key, row in plan.items() if row.get("scene") == "cells"},
                         set(cells_scene.FEATURES) | set(cells_scene.HOLDERS))
        for key in settings_scene.FEATURES:
            self.assertEqual(plan[key]["account"], "scene")
            self.assertNotIn("status", plan[key])
            self.assertNotIn("reason", plan[key])
        # The rule that called the addition's source not stored is gone: the
        # feature reaches its scene instead of a disposition.
        self.assertEqual(plan["Addition.source"]["scene"], "settings")

    def test_forms_are_well_formed(self):
        for version in ("2.20", "2.21", "2.22"):
            cases = scenes.cases(self.plan, version, self.domains, "settings")
            self.assertEqual(len(cases), len(self.cases))
            for case in cases:
                self.assertIn(f'version="{version}"', case.control)
                for xml in (case.control, case.variant):
                    root = ET.fromstring(xml)
                    self.assertEqual(root.tag.split("}")[-1], "Form")
                    rest.target(root, case.host)
                    rest.host_node(rest.target(root, case.host), case.container)

    def test_later_build_element(self):
        """2.22 exports one Gantt chart member the older builds do not know."""
        element = "<d4p1:intervalEditStep>Auto</d4p1:intervalEditStep>"
        for version, present in (("2.20", False), ("2.21", False), ("2.22", True)):
            cases = scenes.cases(self.plan, version, self.domains, "settings")
            gantt = next(c for c in cases if c.key == "GanttChartExtInfo.ganttChart")
            self.assertEqual(element in gantt.variant, present, version)
            # One shape file: the element is inserted, not kept in a second copy.
            self.assertEqual(gantt.variant.count("<d4p1:intervalEditStep>"), int(present))


class TestCellsScene(unittest.TestCase):
    """The `cells` scene: one cell of a stored form body, patched in a saved .cf."""

    UUID = "9f1c5a7e-1d2b-4c3d-8e4f-5a6b7c8d9e0f"

    @classmethod
    def setUpClass(cls):
        cls.plan = scenes.plan(rest.inventory(), "cells")
        cls.domains = scenes.declare_domains(rest.domains(), "cells")
        cls.cases = scenes.cases(cls.plan, "2.20", cls.domains, "cells")

    #: The synthetic body keeps the probe record at [1][0]. The cell's place is
    #: published inside the record; the body path of the record is not.
    RECORD = "[1][0]"

    def cases_of(self, key):
        return [c for c in self.cases if c.key == key]

    def case(self, key, label):
        """A case by its value: the label carries the unit's name and the value."""
        hits = [c for c in self.cases_of(key) if c.label.endswith(":" + label)]
        self.assertTrue(hits, (key, label))
        return hits[0]

    @staticmethod
    def wire_of(text):
        """What the tool publishes for a cell that holds this text."""
        return cells_scene.leaf(fo.parse_brace_ast(text))

    @staticmethod
    def place(key):
        group, index = cells_scene.FEATURES[key]["cell"]
        return ("[" + group + "]" if group else "") + f"[{index}]"

    def body(self, value, index=70, group=None):
        """A body whose record of `ProbeTarget` carries `value` in the cell."""
        members = ["0"] * (index + 1)
        members[index] = value
        if group is not None:
            group = int(group)
            outer = ["0"] * (max(group, 2) + 1)
            outer[group] = "{" + ",".join(members) + "}"
            members = outer
        members[0], members[1], members[2] = "37", '{"#",' + self.UUID + ',1}', '"ProbeTarget"'
        record = "{" + ",".join(members) + "}"
        # The root member 1 is the list of records, so a record sits at [1][0].
        return dict(raw_body="{4,{" + record + "},module,{1}}")

    @staticmethod
    def export(element, owner="AutoCommandBar"):
        return (f'<Form><{owner} name="ProbeTarget" id="-1">'
                f'{element or ""}</{owner}></Form>')

    def test_all_refuses_ordinary_import(self):
        with self.assertRaisesRegex(ValueError, "cells"):
            rest.run(None, {"scene": "all"}, self.plan)

    def published(self, case, place, control, variant, exported, answered):
        """One row through the tool's own classification to its record.

        The plan is the scene's own: a place that differs from the measured
        path comes back from `apply_place` as a conflict.
        """
        case = rest.replace(case, anchor=place, record=self.RECORD)
        owner = "AutoCommandBar" if case.host.endswith("Panel") else case.host
        xml = self.export(exported, owner)
        baseline = dict(control, exported_xml=xml, witness_xml=xml)
        if case.host.endswith("Panel"):
            baseline["untouched_xml"] = self.export("")
        row = rest.measure(case, baseline, dict(variant, exported_xml=self.export(answered, owner)), None)
        platform = rest.assemble({}, [row], self.plan, "cells")
        record, = platform["records"]
        return row, record

    def test_cell_records(self):
        for key, feature in cells_scene.FEATURES.items():
            group, index = feature["cell"]
            control, value = feature["values"][0], feature["values"][1]
            case = self.case(key, value)
            place, tag = self.place(key), feature["tag"]
            if tag == "HorizontalAlign":
                tag = "HAlign"
            self.assertEqual(self.plan[key]["place"], {case.host: [place]}, key)
            row, record = self.published(
                case, place, self.body(control, index, group or None),
                self.body(value, index, group or None),
                f"<{tag}>{control}</{tag}>", f"<{tag}>{value}</{tag}>")
            self.assertEqual(row["status"], "measured_export", key)
            self.assertEqual(record["status"], "measured_export", key)
            self.assertEqual(record["slotPaths"], [place], key)
            self.assertEqual(record["controlWireByPath"][place], self.wire_of(control), key)
            self.assertEqual(record["wireValuesByPath"][place][case.label],
                             self.wire_of(value), key)
            self.assertEqual(record["place"], [place], key)
            self.assertEqual(row["cell"], dict(path=place, control=self.wire_of(control),
                                               probe=self.wire_of(value)), key)
            # The export's answer is published by name and value, not by text.
            self.assertEqual([c["path"] for c in row["exportChanges"]],
                             ["Form." + ("AutoCommandBar" if case.host.endswith("Panel") else case.host) + "." + tag], key)

    def test_control_publishes_its_own_value(self):
        """The control's row is not a slot: it shows what the platform itself wrote."""
        key = "SelectedItemsActionsPanel.fillStdCommands"
        place = self.place(key)
        case = self.case(key, "control")
        self.assertTrue(case.controlValue)
        body = self.body("2", 1, "20")
        exported = self.export("<FillStdCommands>Auto</FillStdCommands>")
        row = rest.measure(rest.replace(case, anchor=place, record=self.RECORD),
                           dict(body, exported_xml=exported, witness_xml=exported, untouched_xml=self.export("")),
                           dict(body, exported_xml=exported), None)
        self.assertEqual(row["status"], "measured_control")
        self.assertEqual(row["cell"], dict(path=place, control=self.wire_of("2"), probe=""))
        self.assertEqual(row["shows"], "Auto")
        # A probe never repeats the value the control holds.
        self.assertEqual(cells_scene.probes_for("2", key), ["0", "1"])
        self.assertEqual(cells_scene.probes_for("0", "FormField.showInCard"), ["1"])
        platform = rest.assemble({}, [row], self.plan, "cells")
        record, = platform["records"]
        self.assertEqual(record["controlValues"],
                         {place: dict(value=self.wire_of("2"), shows="Auto")})

    def test_probes_take_their_own_body(self):
        """Each probe answers from its own form, and a refused form keeps its error."""
        def load(bodies):
            if "bad" in bodies:
                raise cells_scene.Refused("load", "refused", 1)
            # The platform exports every form: the ones a file leaves alone
            # answer with the body it saved.
            saved = dict.fromkeys(("one", "bad", "two", "witness", "other"), "saved")
            return {form: dict(exported_xml=self.export("<A>" + text + "</A>"))
                    for form, text in {**saved, **bodies}.items()}
        answers = cells_scene.patched({"one": "1", "bad": "2", "two": "3"}, load, {"witness"})
        self.assertEqual(set(answers), {"one", "bad", "two", "witness"})
        self.assertIn(">saved<", answers["witness"]["exported_xml"])
        self.assertEqual((answers["bad"]["error"].stage, str(answers["bad"]["error"])), ("load", "refused"))
        self.assertIn(">1<", answers["one"]["exported_xml"])
        self.assertIn(">3<", answers["two"]["exported_xml"])

    def test_every_bisection_needs_the_same_witness(self):
        def load(bodies):
            if len(bodies) > 1:
                raise cells_scene.Refused("load", "bad", 1)
            return {**{name: dict(exported_xml=name) for name in bodies},
                    "twin": dict(exported_xml=next(iter(bodies)))}
        with self.assertRaisesRegex(ValueError, "twin"):
            cells_scene.patched({"a": "a", "b": "b"}, load, {"twin"})
        with self.assertRaisesRegex(ValueError, "twin"):
            cells_scene.patched({"a": "a"}, lambda _: {}, {"twin"})

    @staticmethod
    def panel_body(length=114, flag="1", index=113):
        bar = '{37,{1,uuid-bar},0,0,1,9,"ProbeTarget",0,{"1","2"}}'
        panel = '{22,{1,uuid-panel},1,0,0,11,"Panel",' + ",".join(["0"] * 13 + ["{0,1}"]) + "}"
        members = ["0"] * 114
        members[5] = '"TableTarget"'
        members[59:61] = ["1", bar]
        members[index-1:index+1] = [flag, panel]
        return "{4,{{" + ",".join(members[:length]) + "}},module,{1}}"

    def test_transplant_keeps_the_bar_identity(self):
        body = self.panel_body()
        moved = cells_scene.transplant(body, "11")
        tree = fo.parse_brace_ast(moved)
        record = cells_scene.node_at(tree, cells_scene.record_path(tree, cells_scene.PROBE_NAME))
        self.assertEqual(cells_scene.leaf(record[5]), "11")
        self.assertEqual(cells_scene.leaf(record[6]), '"ProbeTarget"')
        self.assertEqual(cells_scene.leaf(record[1][1]), "uuid-bar")
        self.assertEqual(moved.count("uuid-bar"), 1)
        self.assertEqual(moved.count("uuid-panel"), 1)
        self.assertEqual(moved.count("{22,"), 2)
        self.assertEqual(moved.count("{37,"), 0)
        with self.assertRaises(ValueError):
            cells_scene.transplant(self.panel_body(index=102), "11")
        with self.assertRaises(ValueError):
            cells_scene.transplant(body.replace('"TableTarget"', '"Other"'), "11")

    def test_holder_place(self):
        key = "RowActionsPanelHolder.rowActionsPanel"
        body = self.panel_body()
        self.assertEqual(cells_scene.holder_place(body, key), ("[1][0]", "[113]", ""))
        self.assertEqual(self.plan[key]["place"], {"Table": ["[113]"]})
        for wrong in (self.panel_body(index=102), self.panel_body(flag="2"),
                      self.panel_body(length=113), body.replace(",11,", ",10,"),
                      body.replace('"TableTarget"', '"Other"')):
            with self.assertRaises(ValueError):
                cells_scene.holder_place(wrong, key)
        case = self.case(key, "place")
        for error in (None, rest.NativeError("create", "failed")):
            self.assertNotEqual(rest.measure(case, None, None, error)["status"], "measured_place")

    def test_a_failed_create_hides_the_private_path(self):
        """A cell diagnostic names the private database of the run."""
        unit = next(u for u in cells_scene.units(self.plan, "2.21"))
        session = SimpleNamespace(
            reset=lambda: None, _write_config_tree=lambda *_: None,
            invoke=lambda *_: SimpleNamespace(
                returncode=1, stdout="",
                stderr=r"[ERROR] cannot create C:\Users\alice\work\db\1Cv8.1CD"))
        with tempfile.TemporaryDirectory() as work:
            pairs = list(cells_scene.collect(session, work, [unit]))
        self.assertTrue(pairs)
        for *_, error in pairs:
            self.assertIsInstance(error, rest.NativeError)
            self.assertIn("cannot create", str(error))
            self.assertNotIn("alice", str(error))
            self.assertNotIn("1Cv8.1CD", str(error))

    def test_an_archived_cell_error_is_cleaned(self):
        case = self.cases_of("FormField.fixInCard")[0]
        error = rest.NativeError("create", r"cannot create C:\Users\alice\work\db\1Cv8.1CD")
        with tempfile.TemporaryDirectory() as tmp:
            archive = rest.Archive(Path(tmp))
            restored = archive.unpack(archive.pair(case, None, None, error))[3]
        self.assertIn("cannot create", str(restored))
        self.assertNotIn("alice", str(restored))
        self.assertNotIn("1Cv8.1CD", str(restored))

    def test_a_cell_refusal_keeps_its_lines_in_the_archive(self):
        """A load refusal is a diagnostic of several lines, not one summary."""
        case = self.cases_of("FormField.fixInCard")[0]
        error = cells_scene.Refused("load", "[INFO] loading\n[ERROR] bad value", 1)
        with tempfile.TemporaryDirectory() as tmp:
            archive = rest.Archive(Path(tmp))
            restored = archive.unpack(archive.pair(case, None, None, error))[3]
        self.assertIsInstance(restored, cells_scene.Refused)
        self.assertEqual(str(restored), "[INFO] loading\n[ERROR] bad value")

    def test_an_archived_cell_refusal_of_an_earlier_version_unpacks(self):
        """An earlier archive keeps the whole diagnostic on one line."""
        case = self.cases_of("FormField.fixInCard")[0]
        error = cells_scene.Refused("load", "[INFO] loading | [ERROR] bad value", 1)
        with tempfile.TemporaryDirectory() as tmp:
            archive = rest.Archive(Path(tmp))
            restored = archive.unpack(archive.pair(case, None, None, error))[3]
        self.assertIsInstance(restored, cells_scene.Refused)
        self.assertEqual(str(restored), "[INFO] loading | [ERROR] bad value")

    def collect_row(self, body, change=""):
        unit = next(u for u in cells_scene.units(self.plan, "2.21") if u["name"] == "row")
        forms = {}
        session = SimpleNamespace(reset=lambda: None, _write_config_tree=lambda _, f: forms.update(f),
                                  invoke=lambda *_: SimpleNamespace(returncode=0))
        def load(written):
            if len(fo.parse_brace_ast(body)[1][0]) == 114:
                self.assertEqual(list(written.values()).count(cells_scene.transplant(body, "11")), 2)
            exports = {}
            for form in forms:
                xml = self.export("<FillStdCommands>true</FillStdCommands>" if form in written else "")
                if form not in written and change == "outside":
                    xml = xml.replace("</Form>", "<Other/></Form>")
                if form == unit["witness"] and change == "missing":
                    continue
                if form == unit["witness"] and change == "different":
                    xml = xml.replace("true", "false")
                exports[form] = dict(exported_xml=xml)
            return exports
        members = {cells_scene.uid_of(unit["form"]) + ".0": body}
        with tempfile.TemporaryDirectory() as work, patch.object(fo, "read_cf_members", return_value=members), \
                patch.object(fo, "decode_cf_text_member", side_effect=lambda b: b), \
                patch.object(cells_scene, "load_with", return_value=load):
            archive = rest.Archive(Path(work))
            return [rest.measure(*archive.unpack(archive.pair(*pair)))
                    for pair in cells_scene.collect(session, work, [unit])]

    def test_panel_witness_and_archived_boundary(self):
        for change in ("outside", "missing", "different"):
            with self.assertRaises(ValueError):
                self.collect_row(self.panel_body(), change)
        rows = self.collect_row(self.panel_body())
        self.assertEqual(rows[-1]["status"], "measured_place")
        for short in (self.panel_body(length=98), self.panel_body(length=113, flag="0")):
            rows = self.collect_row(short)
            self.assertEqual({r["status"] for r in rows}, {"absent"})
            self.assertTrue(all("TableTarget" in r["reason"] for r in rows))
        for bad in (self.panel_body(index=102), self.panel_body().replace("ProbeTarget", "Other")):
            with self.assertRaises(ValueError):
                self.collect_row(bad)

    def test_export_changes_align_siblings(self):
        """An element the export adds does not make its shifted siblings differ."""
        form = "<F><A/>{}<B i='1'><C>x</C></B>\n\t</F>"
        changes = rest.export_changes(rest.ET.fromstring(form.format("")),
                                      rest.ET.fromstring(form.format("<Pin>true</Pin>\n\t\t")))
        self.assertEqual(changes, [dict(path="F.Pin", control=None, probe="true")])
        changes = rest.export_changes(
            rest.ET.fromstring(form.format("")),
            rest.ET.fromstring(form.format("").replace(">x<", ">y<")))
        self.assertEqual(changes, [dict(path="F.B.C", control="x", probe="y")])

    def test_only_the_named_owner_and_property_answer(self):
        case = rest.replace(self.case("FormField.fixInCard", "1"), anchor="[70]", record=self.RECORD)
        xml = '<Form><InputField name="Other">{}</InputField><InputField name="ProbeTarget">{}</InputField></Form>'
        pin = "<FixInCard>true</FixInCard>"
        control = dict(self.body("0"), exported_xml=xml.format("", ""))
        control["witness_xml"] = control["exported_xml"]
        for wrong in (xml.format(pin, ""), xml.format("", "<SomethingElse>true</SomethingElse>"),
                      xml.format("", '<FixInCard n="1"/>'), self.export(pin)):
            row = rest.measure(case, control, dict(self.body("1"), exported_xml=wrong), None)
            self.assertEqual(row["status"], "unproven", wrong)
        body = dict(self.body("0"), exported_xml=xml.format(pin, "<FixInCard>false</FixInCard>"))
        body["witness_xml"] = body["exported_xml"]
        row = rest.measure(rest.replace(case, controlValue=True), body, body, None)
        self.assertEqual(row["shows"], "false")

    def test_export_preserves_attributes_text_tails_and_sibling_positions(self):
        def changes(left, right):
            return rest.export_changes(ET.fromstring("<F>" + left + "</F>"),
                                       ET.fromstring("<F>" + right + "</F>"))
        for a, b in (('<A n="1"/>', '<A n="2"/>'), ("<A/>x", "<A/>y"),
                     ("<A> x </A>", "<A>x</A>")):
            change, = changes(a, b)
            self.assertNotEqual(change["control"], change["probe"])
        self.assertFalse(changes("<A/>\n  <B/>", "<A/><B/>"))
        self.assertEqual(len({x["path"] for x in changes("<A/><A/>", "")}), 2)

    def test_a_refused_value_keeps_the_other_answers(self):
        case = rest.replace(self.case("FormField.fixInCard", "1"), anchor="[70]", record=self.RECORD)
        control = dict(self.body("2"), exported_xml=self.export("", "InputField"))
        control["witness_xml"] = control["exported_xml"]
        probe = dict(self.body("1"), exported_xml=self.export("<FixInCard>true</FixInCard>", "InputField"))
        rows = [rest.measure(rest.replace(case, label="field:control", controlValue=True),
                             control, control, None), rest.measure(case, control, probe, None)]
        failed = rest.replace(case, label="field:3")
        for stage in ("timeout", "output", "create", "load", "export"):
            fault = rest.measure(failed, control, None, rest.NativeError(stage, "no"))
            summary = rest.export_summary({}, [*rows, fault])
            self.assertEqual(summary["status"], "native_error")
            self.assertNotIn("refusedValues", summary)
        with tempfile.TemporaryDirectory() as directory:
            archive = rest.Archive(Path(directory))
            entry = archive.pair(failed, control, None, cells_scene.Refused("load", "no", 1))
            refused = rest.measure(*archive.unpack(entry))
        record = rest.export_summary({}, [*rows, refused])
        self.assertEqual(record["status"], "measured_export")
        self.assertEqual(record["refusedValues"], {"field:3": "load"})
        self.assertEqual(rest.export_summary({}, [rows[0], refused])["status"], "refused")
        # Windows ibcmd returns unsigned -1 with a platform diagnostic.
        cells_scene.Refused("export", "[ERROR] bad value", 0xffffffff)
        for code, message in ((-9, "[ERROR] killed"), (2**31, "fatal"), (1, ""), (1, "crash"),
                              (0xc0000005, "[ERROR] fault"), (1, "[INFO] exporting")):
            with self.assertRaises(rest.NativeError):
                cells_scene.Refused("load", message, code)

    def test_two_forms_must_agree(self):
        key = "AutoCommandBar.appearanceMode"
        case = rest.replace(self.case(key, "1"), anchor=self.place(key), record=self.RECORD)
        def pair(name, before, after):
            control = dict(self.body("0", 3, 20), exported_xml=self.export(
                "<AppearanceMode>" + before + "</AppearanceMode>"))
            control["witness_xml"] = control["exported_xml"]
            variant = dict(self.body("1", 3, 20), exported_xml=self.export(
                "<AppearanceMode>" + after + "</AppearanceMode>"))
            return [rest.measure(rest.replace(case, label=name + ":control", controlValue=True),
                                 control, control, None),
                    rest.measure(rest.replace(case, label=name + ":1"), control, variant, None)]
        rows = pair("bar-form", "Auto", "CommandBar")
        for values in (("Auto", "Other"), ("Other", "CommandBar"), ("Auto", "Auto")):
            self.assertEqual(rest.export_summary({}, rows + pair("bar-table", *values))["status"],
                             "ambiguous")
        other = pair("bar-table", "Auto", "CommandBar")
        other[1] = dict(label="bar-table:1", cellPath=self.place(key), status="refused",
                        message="bad value", reasonClass="load")
        self.assertEqual(rest.export_summary({}, rows + other)["status"], "ambiguous")
        same = pair("bar-form", "Auto", "Auto")
        self.assertEqual(rest.export_summary({}, same)["observedDefaults"], ["bar-form:1"])

    def test_no_change_and_unproven(self):
        case = self.case("FormField.fixInCard", "1")
        place = self.place("FormField.fixInCard")
        # The body moved, the export answered nothing: the property is not exported.
        row, record = self.published(case, place, self.body("0"), self.body("1"),
                                     "<FixInCard>true</FixInCard>", "<FixInCard>true</FixInCard>")
        self.assertEqual(row["status"], "no_storage_change")
        self.assertEqual(record["status"], "no_storage_change")
        self.assertEqual(record["observedDefaults"], [])
        # Two elements differ: the cell cannot be tied to one property.
        row, _ = self.published(case, place, self.body("0"), self.body("1"),
                                "<FixInCard>true</FixInCard>",
                                "<FixInCard>false</FixInCard><AppearanceMode>Auto</AppearanceMode>")
        self.assertEqual(row["status"], "unproven")
        self.assertIn("more than one element", row["reason"])
        # A body whose cell did not move proves nothing either.
        row = rest.measure(rest.replace(case, anchor=place, record=self.RECORD),
                           self.body("1"), self.body("1"), None)
        self.assertEqual(row["status"], "ambiguous")

    def test_absent_cell(self):
        """A build whose record has no such cell publishes the absence, not a guess."""
        case = self.case("FormField.fixInCard", "1")
        place = self.place("FormField.fixInCard")
        body = self.body("0", 69)
        tree = fo.parse_brace_ast(body["raw_body"])
        self.assertIsNone(cells_scene.cell_path(tree, "", 70))
        with self.assertRaises(ValueError):
            cells_scene.cell_path(fo.parse_brace_ast(body["raw_body"].replace("ProbeTarget", "Other")), "", 70)
        with self.assertRaises(ValueError):
            cells_scene.cell_path(tree, "20", 3)
        case = rest.replace(case, anchor=place, record=self.RECORD, absent="check boundary")
        for unsupported in (None, self.body("1", 70)):
            self.assertNotEqual(rest.measure(case, unsupported, None, None)["status"], "absent")
        row = rest.measure(case, body, None, None)
        self.assertEqual(row["status"], "absent")
        self.assertIn("[70]", row["reason"])
        platform = rest.assemble({}, [row], self.plan, "cells")
        record, = platform["records"]
        self.assertEqual(record["status"], "absent")
        self.assertTrue(record["reason"])

    def test_patched_body_changes_one_cell(self):
        """The patch rewrites the named cell and leaves every other byte alone."""
        body = self.body("1")["raw_body"]
        path = (1, 0, 70)
        patched = cells_scene.edited(body, path, "0")
        self.assertEqual(len(body), len(patched))
        before = {p: body[a:b] for p, a, b in cells_scene.spans(body)}
        after = {p: patched[a:b] for p, a, b in cells_scene.spans(patched)}
        self.assertEqual(sorted(before), sorted(after))
        scalars = {p for p in before if not before[p].startswith("{")}
        self.assertEqual({p for p in scalars if before[p] != after[p]}, {path})
        self.assertEqual((before[path], after[path]), ("1", "0"))
        self.assertEqual(cells_scene.leaf(cells_scene.node_at(fo.parse_brace_ast(patched), path)), "0")
        # The record and its cell are found by name, not by a hard-coded offset.
        tree = fo.parse_brace_ast(body)
        self.assertEqual(cells_scene.cell_path(tree, "", 70), path)
        self.assertIsNone(cells_scene.cell_path(tree, "", 200))
        nested = fo.parse_brace_ast(self.body("1", 3, 20)["raw_body"])
        self.assertEqual(cells_scene.cell_path(nested, "20", 3), (1, 0, 20, 3))

    def test_accounts(self):
        features = set(cells_scene.FEATURES) | set(cells_scene.HOLDERS)
        self.assertTrue(features <= set(self.plan))
        for key in features:
            self.assertEqual(self.plan[key]["account"], "scene")
            self.assertEqual(self.plan[key]["scene"], "cells")
            self.assertNotIn("status", self.plan[key])
            self.assertNotIn("reason", self.plan[key])
            self.assertIn("place", self.plan[key])
        self.assertEqual({c.key for c in self.cases}, features)
        self.assertEqual(len(self.cases), 44)
        # Two forms carry the same cell: their cases must not share an archive name.
        self.assertEqual(len({c.name for c in self.cases}), len(self.cases))
        for key in cells_scene.FEATURES:
            labels = {c.label.split(":", 1)[1] for c in self.cases_of(key)}
            self.assertEqual(labels, set(cells_scene.FEATURES[key]["values"]) | {"control"}, key)
        # The scene's statuses count as measured ones for the merged report.
        self.assertIn("measured_export", rest.SUCCESSFUL)
        self.assertIn("measured_place", rest.SUCCESSFUL)
        # The inventory keeps its totals: the scene moves accounts, not features.
        inventory = rest.inventory()
        self.assertEqual(len(inventory), 919)
        self.assertEqual(sum(1 for row in inventory.values() if row["group"] != "phase0"), 326)
        self.assertEqual(self.counted(inventory),
                         {"not_probed": 114, "phase0": 589, "supplement": 190, "transient": 26})
        # Eleven features leave their accounts for the scene, nothing else moves.
        self.assertEqual(self.counted(self.plan),
                         {"not_probed": 114, "phase0": 587, "scene": 11,
                          "supplement": 187, "transient": 20})

    @staticmethod
    def counted(rows):
        counts = {}
        for row in rows.values():
            counts[row["account"]] = counts.get(row["account"], 0) + 1
        return counts

    def test_forms_are_well_formed(self):
        units = {"bar-form", "bar-table", "field", "group", "row", "selected"}
        for version in ("2.20", "2.21", "2.22"):
            cases = scenes.cases(self.plan, version, self.domains, "cells")
            self.assertEqual(len(cases), 44)
            self.assertEqual({c.label.split(":", 1)[0] for c in cases}, units)
            for case in cases:
                self.assertIn(f'version="{version}"', case.control)
                for xml in (case.control, case.variant):
                    root = ET.fromstring(xml)
                    self.assertEqual(root.tag.split("}")[-1], "Form")
                    # Every name of a form is unique: a probe target is one element.
                    seen = [x.get("name") for x in root.iter() if x.get("name")]
                    self.assertEqual(len(seen), len(set(seen)), case.key)
                    # An addition names an element the form has.
                    for item in root.iter("{http://v8.1c.ru/8.3/xcf/logform}Item"):
                        self.assertIn(item.text, seen, case.key)


if __name__ == "__main__":
    unittest.main()
