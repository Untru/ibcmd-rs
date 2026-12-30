"""Offline tests for the supplementary managed form measurements."""

import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import form_oracle_rest as rest


class PlanTests(unittest.TestCase):
    def test_partition(self):
        plan = rest.inventory()
        counts = Counter(row["group"] for row in plan.values())
        self.assertEqual(sum(counts.values()), 919)
        self.assertEqual(counts, {"phase0": 593, "A": 65, "B": 59, "C": 202})
        self.assertEqual(sum(r["account"] == "transient" for r in plan.values()), 26)
        self.assertTrue(all(r.get("reason") == "stage 2" for r in plan.values()
                            if r["account"] == "not_probed"))
        self.assertEqual(plan["DynamicListExtInfo.queryText"]["account"], "not_probed")
        self.assertEqual(plan["Form.baseForm"]["reason"], "stage 2")
        self.assertEqual(plan["Form.interfaceType"]["account"], "supplement")

    def test_shared_hosts(self):
        plan = rest.inventory()
        hosts = {"Form", *(h for h, _, _ in rest.fo.CONTROL_KIND_TEMPLATES)}
        for key in ("Visible.visible", "Titled.title", "FormField.readOnly",
                    "FormGroup.type", "DataItem.dataPath", "Decoration.shortcut"):
            self.assertEqual(set(plan[key]["hosts"]), hosts)


class DiffTests(unittest.TestCase):
    def test_middle_and_ambiguous(self):
        changes = rest.diff(["a", "b", "c"], ["a", "x", "y", "b", "c"])
        self.assertEqual([d["probe"] for d in changes], ["5", "x", "y"])
        self.assertEqual(changes[0]["inserted"], [[1, 3]])
        with self.assertRaises(rest.Uncertain):
            rest.diff(["a"], ["a", "a"])

    def test_full_diff_and_guid(self):
        before = ["aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"] * 40
        after = ["bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"] * 40
        changes = rest.diff(before, after)
        self.assertEqual(len(changes), 40)
        self.assertEqual(changes[-1]["probe"], after[-1])

    def test_identity(self):
        name = rest.fo.BraceString("ProbeTarget")
        wanted = [["87", "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"], *(["z"] * 20), name]
        tree = [[name], ["88", name], wanted]
        self.assertIs(rest.locate(tree, "InputField", "87"), wanted)
        with self.assertRaises(rest.Uncertain):
            rest.locate(tree + [wanted], "InputField", "87")


class CollectionTests(unittest.TestCase):
    def test_rejection_and_resume(self):
        def case(key):
            xml = rest.fo.wrap_form_xml("2.22")
            return rest.Case(key, "Form", "int", "Size", "7", "<Size>7</Size>",
                             xml, rest.fo.wrap_form_xml("2.22", "<Size>7</Size>"))

        cases = list(map(case, ("A.first", "B.second", "C.third")))
        session = Mock()
        output = {"raw_body": "{rev,{bag}}", "exported_xml": "<Form/>"}

        def batch(forms):
            if cases[-1].name in forms:
                raise InterruptedError()
            bad = {n: "invalid Size" for n, xml in forms.items()
                   if n == cases[0].name and "<Size>" in xml}
            return {n: output for n in forms if n not in bad}, bad

        session.run_batch.side_effect = batch
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            with self.assertRaises(InterruptedError):
                rest.collect(session, cases, path, 2)
            session.run_batch.reset_mock()
            session.run_batch.side_effect = lambda forms: ({n: output for n in forms}, {})
            rows = rest.collect(session, cases, path, 2)
            self.assertEqual([r["status"] for r in rows],
                             ["refused", "no_storage_change", "no_storage_change"])
            self.assertEqual(session.run_batch.call_count, 2)
            for call in session.run_batch.call_args_list:
                self.assertEqual(list(call.args[0]), [cases[-1].name])

    def test_unmarked_work(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "foreign").touch()
            with self.assertRaises(ValueError):
                rest.prepare(path, 0)
            self.assertEqual([p.name for p in path.iterdir()], ["foreign"])


class ScalarTests(unittest.TestCase):
    def test_group_a_and_uncapped_domain(self):
        plan = {k: v for k, v in rest.inventory().items() if v["group"] == "A"}
        domains = rest.domains()
        domains["ButtonRepresentation"] = [f"Literal{i}" for i in range(17)]
        cases = rest.generate(plan, "2.22", domains)
        self.assertEqual(len({c.key for c in cases}), 65)
        self.assertEqual(len([c for c in cases if c.key == "Button.representation"]), 17)
        self.assertEqual(len({c.key for c in cases if c.kind == "Boolean"}), 49)
        for key, row in plan.items():
            samples = [c for c in cases if c.key == key and c.host == row["hosts"][0]]
            self.assertGreaterEqual(len(samples), 2)
            if row["modelType"] == "Boolean":
                self.assertEqual({c.label for c in samples}, {"true", "false"})
                for case in samples:
                    self.assertNotIn("<" + case.tag + ">", case.control)
                    self.assertIn(case.fragment, case.variant)
                    self.assertIn('version="2.22"', case.variant)

    def test_build_profiles(self):
        p = rest.profile("8.5.4." + "9999:2.22", Path("tools"))
        self.assertEqual(p.xml_version, "2.22")
        self.assertEqual(p.compat_mode, "Version8_5_4")
        for entry in ("8.3.26." + "9999:2.20", "8.5.4." + "9999:2.19", "unknown"):
            with self.assertRaises(ValueError):
                rest.profile(entry, Path("tools"))


class ContextTests(unittest.TestCase):
    def test_context_and_templates(self):
        cases = rest.generate(rest.inventory(), "2.22", rest.domains())
        for case in cases:
            root = rest.ET.fromstring(case.variant)
            rest.target(root, case.host)
            if case.key == "Button.commandName":
                self.assertEqual(case.variant.count("<CommandName>"), 1)
                self.assertIn('name="' + case.label.split(".")[-1] + '"', case.control)
            if case.key == "InputFieldExtInfo.choiceParameterLinks":
                self.assertIn('name="SourceA"', case.control)
                self.assertIn('name="SourceB"', case.control)
                self.assertIn(case.label, case.fragment)
            if case.key == "DataItem.dataPath":
                self.assertIn('<Attribute name="' + case.label + '"', case.control)
                self.assertEqual(case.control, case.variant.replace(case.fragment, ""))
        for key in ("EventHandler.name", "AbstractFormAttribute.valueType",
                    "FormCommand.action", "FormParameter.keyParameter", "Form.attributes",
                    "InputFieldExtInfo.typeLink", "FormChoiceListDesTimeValue.presentation"):
            self.assertGreaterEqual(len({c.label for c in cases if c.key == key}), 2)


class FakeIbcmd(rest.Native):
    """A synthetic writer with its own storage convention."""

    interference = False

    def attempt(self, directory, forms):
        result = {}
        for name, xml in forms.items():
            root = rest.ET.fromstring(xml)
            node = next(x for x in root.iter() if x.get("name") == "ProbeTarget")
            fields = {x.tag.split("}")[-1]: x.text for x in node}
            if "Visible" in fields and node.tag.endswith("InputField"):
                return {}, f"CommonForms/{name}/Ext/Form.xml: invalid Visible"
            nullable = {None: "missing", "false": "off", "true": "on"}[fields.get("ChoiceButton")]
            mode = ["First", "Second", "Third", "Fourth", "Fifth"].index(
                fields.get("Representation", "First"))
            if self.interference and len(forms) > 1 and "Representation" in fields:
                mode += 10
            bits = 64 | (8 if fields.get("Visible") == "true" else 0)
            link = rest.uuid.uuid5(rest.uuid.NAMESPACE_DNS, fields.get("CommandName", "empty"))
            insert = ",extra" if fields.get("Width") else ""
            body = ('{outer,{"ProbeTarget","unrelated"},{' + node.get("id") +
                    ',"ProbeTarget",{abc,{left' + insert + ',right},' +
                    f'{nullable},{link},{bits},{mode}' + '}}}')
            result[name] = dict(raw_body=body, exported_xml=xml)
        return result, None


class PipelineTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name) / "work"
        build = "8.5.4." + "9999"
        exe = Path(temp.name) / build / "bin/ibcmd.exe"
        exe.parent.mkdir(parents=True)
        exe.write_bytes(b"synthetic writer")
        self.common = ["--work", str(self.work)]
        self.native = self.common + ["--ibcmd-root", temp.name, "--min-free-gb", "0"]
        self.spec = build + ":2.22"
        plan = rest.inventory()
        keys = ("Button.representation", "Button.commandName", "InputFieldExtInfo.choiceButton",
                "Visible.visible", "Group.width")
        small = {k: dict(plan[k], hosts=["InputField", "Button"]) for k in keys}
        values = rest.domains()
        values["ButtonRepresentation"] = ["First", "Second", "Third", "Fourth", "Fifth"]
        for name, value in (("inventory", lambda: small), ("domains", lambda _: values),
                            ("Native", FakeIbcmd)):
            mock = patch.object(rest, name, value)
            mock.start()
            self.addCleanup(mock.stop)

    def test_roundtrip(self):
        rest.main(["run", *self.native, "--platforms", self.spec])
        rest.main(["build", *self.common])
        output, = self.work.glob("form-oracle-rest-*.json")
        summary = self.work / "summary.md"
        original = (output.read_bytes(), summary.read_bytes())
        rest.main(["build", *self.common])
        self.assertEqual((output.read_bytes(), summary.read_bytes()), original)
        records = rest.read(output)["platforms"][0]["records"]
        props = {(r["hostKind"], r["feature"]): r for r in records}
        self.assertEqual(props["InputField", "Visible.visible"]["status"], "refused")
        self.assertIn("invalid Visible", str(props["InputField", "Visible.visible"]["message"]))

        def mapping(host, key):
            row = props[host, key]
            self.assertEqual(row["status"], "measured")
            return next(iter(row["wireValuesByPath"].values()))

        self.assertEqual(mapping("Button", "Visible.visible"), {"true": "72"})
        self.assertEqual(list(props["Button", "Visible.visible"]["xorByPath"].values()),
                         [{"true": 8}])
        self.assertEqual(mapping("InputField", "InputFieldExtInfo.choiceButton"),
                         {"false": "off", "true": "on"})
        self.assertEqual(set(props["InputField", "InputFieldExtInfo.choiceButton"]
                             ["controlWireByPath"].values()), {"missing"})
        self.assertEqual(mapping("Button", "Button.representation")["enum_Fifth"], "4")
        self.assertEqual(len(props["Button", "Button.representation"]["probes"]), 5)
        self.assertTrue(all(rest.fo.UUID_RE.fullmatch(v)
                            for v in mapping("Button", "Button.commandName").values()))
        width = props["Button", "Group.width"]
        self.assertEqual(width["status"], "multi_slot")
        self.assertEqual(len(width["slotPaths"]), 2)
        self.assertEqual(rest.main(["verify", *self.native]), 0)

    def test_interference(self):
        with patch.object(FakeIbcmd, "interference", True):
            rest.main(["run", *self.native, "--platforms", self.spec])
            rest.main(["build", *self.common])
            self.assertEqual(rest.main(["verify", *self.native]), 1)
            self.assertIn("Button.representation", (self.work / "verify.json").read_text())


class ReplayTests(unittest.TestCase):
    def test_stratification(self):
        ref = rest.read(rest.MATRIX)["platforms"][0]
        selected, cases = rest.reference_cases(ref)
        self.assertGreaterEqual(len(selected), 60)
        self.assertEqual({case.host for case in cases},
                         {r["hostKind"] for fs in ref["properties"].values()
                          for r in fs.values() if "probes" in r})
        self.assertEqual({(case.key, case.label) for case in cases},
                         {(key, label) for key, row in selected.items() for label in row["probes"]})
        records = [dict(hostKind=h, feature=str(n), status="measured")
                   for h in rest.HOSTS for n in range(80)]
        pairs = rest.sample(records)
        self.assertEqual(pairs, rest.sample(records[::-1]))
        self.assertEqual(set(rest.HOSTS), {h for h, _ in pairs})
        self.assertGreaterEqual(len(pairs) * 20, len(records))

    def test_ignored_properties_are_not_defaults(self):
        rows = [dict(hostKind="Form", feature="Fake.toggle", label=v, xmlTag="Toggle",
                     modelType="Boolean", status="no_storage_change", xmlExport="omitted")
                for v in ("true", "false")]
        self.assertEqual(rest.summarize(rows)["observedDefaults"], [])

    def test_refuse_environment_failure(self):
        with tempfile.TemporaryDirectory() as tmp:
            session = rest.Native(None, Path(tmp), 0, 2)
            try:
                session.attempt = Mock(return_value=({}, "Access denied CommonForms/P/Ext/Form.xml"))
                with self.assertRaises(RuntimeError):
                    session.run_batch({"P": "<Form/>"})
            finally:
                session.close()


class NestedTests(unittest.TestCase):
    def test_isolate_nested_choice_and_handler(self):
        keys = ("FormChoiceListDesTimeValue.presentation", "FormChoiceListDesTimeValue.picture",
                "FormChoiceListDesTimeValue.value", "EventHandler.event", "EventHandler.name")
        plan = {k: r for k, r in rest.inventory().items() if k in keys}
        for c in rest.generate(plan, "2.22", rest.domains()):
            if c.key.startswith("FormChoice"):
                self.assertIn("<xr:Item>", c.control)
                if c.key.endswith(".value"):
                    self.assertIn("<v8:content>Label</v8:content>", c.control)
                else:
                    self.assertIn('type="xs:string">Item</xr:Value>', c.control)
            elif c.key == "EventHandler.event":
                self.assertIn(">ProbeHandler</Event>", c.control)
            else:
                self.assertIn("<Event name=", c.control)
            self.assertNotEqual(c.control, c.variant)
