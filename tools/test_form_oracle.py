#!/usr/bin/env python3
"""Offline unit tests for clean-room `tools/form_oracle.py`."""

from __future__ import annotations

import sys
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import form_oracle as fo  # noqa: E402
import form_oracle_rest as rest  # noqa: E402
import form_oracle_scenes_forms as scenes  # noqa: E402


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


class TestFormOracle(unittest.TestCase):
    def test_parse_brace_ast_roundtrip(self) -> None:
        raw = '{4,{50,1,2,"Hello ""World""",{0,{1,00000000-0000-0000-0000-000000000000}}},""}'
        ast = fo.parse_brace_ast(raw)
        self.assertEqual(ast[0], "4")
        self.assertEqual(ast[1][0], "50")
        self.assertEqual(ast[1][3], fo.BraceString('Hello "World"'))
        self.assertEqual(ast[1][4][1][1], "00000000-0000-0000-0000-000000000000")
        self.assertEqual(ast[2], fo.BraceString(""))

    def test_diff_ast_ignores_random_uuids_and_finds_slot(self) -> None:
        ctrl = fo.parse_brace_ast("{37,{1,11111111-1111-1111-1111-111111111111},0,1,{36,0,1}}")
        probe = fo.parse_brace_ast("{37,{1,22222222-2222-2222-2222-222222222222},0,0,{36,0,2}}")
        diffs = fo.diff_ast(ctrl, probe)
        paths = [(d["path"], d["control"], d["probe"]) for d in diffs]
        self.assertEqual(paths, [("[3]", "1", "0"), ("[4][2]", "1", "2")])

    def test_find_element_by_name_and_subbag(self) -> None:
        ast = fo.parse_brace_ast(
            '{4,{50,1,77ffcc29-7f2d-4223-b22f-19666e7250ba,{37,{1,aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa},"ProbeTarget",1,{36,0,0,1}}}}'
        )
        found = fo.find_element_by_name(ast, "ProbeTarget")
        self.assertIsNotNone(found)
        clsid, elem = found
        self.assertEqual(clsid, "77ffcc29-7f2d-4223-b22f-19666e7250ba")
        self.assertEqual(elem[0], "37")
        sub = fo.find_subbag_info(elem)
        self.assertEqual(sub, {"slot": 4, "preceded_by_flag": True, "rev": 36, "len": 4})

    def test_diff_ast_expanded_list_preserves_all_entries_and_filters_uuids(self) -> None:
        ctrl = fo.parse_brace_ast("{0}")
        probe_a = fo.parse_brace_ast("{1,11111111-1111-1111-1111-111111111111,0,0,0,0,2}")
        probe_b = fo.parse_brace_ast("{1,22222222-2222-2222-2222-222222222222,0,0,0,0,3}")
        diffs_a = {d["path"]: d["probe"] for d in fo.diff_ast(ctrl, probe_a)}
        diffs_b = {d["path"]: d["probe"] for d in fo.diff_ast(ctrl, probe_b)}
        self.assertEqual(diffs_a["[6]"], "2")
        self.assertEqual(diffs_b["[6]"], "3")

    def test_merge_tag_orders_topological(self) -> None:
        merged = fo.merge_tag_orders([
            ["AutoMaxHeight", "ContextMenu", "ExtendedTooltip"],
            ["AutoMaxWidth", "ContextMenu", "ExtendedTooltip"],
            ["AutoMaxHeight", "AutoMaxWidth", "BorderColor", "ContextMenu"],
        ])
        self.assertLess(merged.index("AutoMaxHeight"), merged.index("AutoMaxWidth"))
        self.assertLess(merged.index("AutoMaxWidth"), merged.index("BorderColor"))
        self.assertLess(merged.index("BorderColor"), merged.index("ContextMenu"))
        self.assertLess(merged.index("ContextMenu"), merged.index("ExtendedTooltip"))

    def test_sanitize_error_strips_paths(self) -> None:
        san = fo.sanitize_error(
            r"Error in C:\Users\Test\Temp\Probe.xml and file://C:/foo/bar.xml and /tmp/a/b.xml"
        )
        self.assertNotIn("C:\\", san)
        self.assertNotIn("file://", san)
        self.assertNotIn("/tmp/", san)

    def test_committed_phase0_matrix_invariants(self) -> None:
        import json

        matrix_path = (
            Path(__file__).resolve().parent.parent
            / "crates"
            / "ibcmd-schema"
            / "data"
            / "form-oracle-matrix-8.3.27-8.5.1-8.5.4.json"
        )
        data = json.loads(matrix_path.read_text(encoding="utf-8"))
        self.assertEqual(data["schemaVersion"], 1)
        self.assertFalse(data["provenance"]["privateInputUsed"])
        by_ver = {p["platform"]: p for p in data["platforms"]}
        self.assertEqual(set(by_ver.keys()), {"8.3.27.2214", "8.5.1.1150", "8.5.4.2072"})
        self.assertGreaterEqual(by_ver["8.3.27.2214"]["stats"]["features_measured_slot"], 490)
        self.assertGreaterEqual(by_ver["8.5.1.1150"]["stats"]["features_measured_slot"], 540)
        self.assertGreaterEqual(by_ver["8.5.4.2072"]["stats"]["features_measured_slot"], 540)
        # Verify key cross-platform revision progression
        self.assertEqual(by_ver["8.3.27.2214"]["controlKinds"]["Form"]["elementRev"], "50")
        self.assertEqual(by_ver["8.5.1.1150"]["controlKinds"]["Form"]["elementRev"], "59")
        self.assertEqual(by_ver["8.3.27.2214"]["controlKinds"]["PictureField"]["subbag"]["rev"], 10)
        self.assertEqual(by_ver["8.5.1.1150"]["controlKinds"]["PictureField"]["subbag"]["rev"], 12)
        self.assertEqual(by_ver["8.5.4.2072"]["controlKinds"]["PictureField"]["subbag"]["rev"], 14)
        self.assertEqual(by_ver["8.5.4.2072"]["controlKinds"]["RepresentableDocumentField"]["status"], "accepted")


if __name__ == "__main__":
    unittest.main()
