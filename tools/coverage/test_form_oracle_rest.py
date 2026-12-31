"""Offline tests for the supplementary managed form measurements."""

import io
import json
import re
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest.mock import MagicMock, Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import form_oracle_rest as rest


class PlanTests(unittest.TestCase):
    def assert_portable(self, text):
        guard = (rest.ROOT / "tools/validate-edt-corpus.ps1").read_text(encoding="utf-8")
        block = guard.split("$script:AbsolutePathPatterns = @(", 1)[1].split("\n)", 1)[0]
        patterns = re.findall(r"'([^']+)'", block)
        self.assertEqual(len(patterns), 5)
        # Python's Unicode \w covers letters, numbers and underscore.
        checks = [re.compile(p.replace(r"\p{L}\p{N}_", r"\w")) for p in patterns]

        def check(value):
            if isinstance(value, str):
                for pattern in checks:
                    self.assertIsNone(pattern.search(value), pattern.pattern)
            elif isinstance(value, dict):
                for key, item in value.items():
                    check(key)
                    check(item)
            elif isinstance(value, list):
                for item in value:
                    check(item)

        check(text)
        report = json.loads(text)
        check(report)
        return report

    def test_slim_message_string(self):
        record = dict(status="control_refused", message=r"relative src\module\file.h")
        self.assertEqual(rest.slim_record(record)["message"], ["relative src/module/file.h"])
        both = rest.slim_record(dict(status="refused", message=[r"a\b", "c"]))
        self.assertEqual(both["message"], ["a/b", "c"])

    def test_slim_rewrites(self):
        supplied = '<V xmlns="urn:v" xmlns:t="urn:t" t:type="T"> a &amp; b <Item id="1" /> tail</V>'
        exported = supplied.replace('id="1" />', 'id="2"> new </Item><Item />')
        path = "/{urn:v}V[1]/{urn:v}Item[1]"
        record = dict(status="normalized", normalized={supplied: exported, "Auto": "Show"},
                      message=[r"relative src\module\file.h"],
                      typeChanges={"test": [dict(path=path, supplied="T", exported=None)]})
        slim = rest.slim_record(record)
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / "slim-test.json"
            rest.save(file, dict(platforms=[dict(records=[slim])]))
            text = file.read_text(encoding="utf-8")
        saved, = self.assert_portable(text)["platforms"][0]["records"]
        self.assertEqual(saved["message"], ["relative src/module/file.h"])
        self.assertEqual(saved["typeChanges"]["test"][0]["path"], "{urn:v}V[1].{urn:v}Item[1]")
        self.assertEqual(record["typeChanges"]["test"][0]["path"], path)
        self.assertEqual(record["normalized"][supplied], exported)

        def restore(node):
            element = rest.ET.Element(node["tag"], node["attributes"])
            element.text = node["text"]
            element.tail = node.get("tail")
            element.extend(restore(child) for child in node["children"])
            return element

        pairs = saved["normalized"]
        self.assertIn(dict(supplied="Auto", exported="Show"), pairs)
        xml, = [p for p in pairs if isinstance(p["supplied"], dict)]
        for key, original in (("supplied", supplied), ("exported", exported)):
            self.assertEqual(rest.ET.tostring(restore(xml[key])), rest.ET.tostring(rest.ET.fromstring(original)))

    def test_committed_measurements(self):
        matrix = {p["platform"].rsplit(".", 1)[0]: p for p in rest.read(rest.MATRIX)["platforms"]}
        features = set(rest.inventory())
        self.assertEqual(len(features), 919)
        builds = {"8.3.27.2214": 337, "8.5.1.1621": 353, "8.5.4.2145": 352}
        for build, overlap in builds.items():
            file = rest.DATA / f"form-oracle-rest-{build}.json"
            self.assertLess(file.stat().st_size, 3_000_000)
            report = self.assert_portable(file.read_text(encoding="utf-8"))
            self.assertEqual(set(report["features"]), features)
            platform, = report["platforms"]
            self.assertEqual(platform["platform"], build)
            self.assertNotIn("noise", platform)
            self.assertEqual(report["source"]["release"], build)
            reference = matrix[build.rsplit(".", 1)[0]]["properties"]
            compared = 0
            for record in platform["records"]:
                host = record["hostKind"]
                key = record.get("feature")
                identity = build, host, key
                self.assertNotIn("probes", record, identity)
                paths = set()
                for field in ("slotPaths", "regionPaths", "controlWireByPath", "wireValuesByPath", "slotRoles"):
                    paths.update(record.get(field, ()))
                if "containerSlot" in record:
                    paths.add(record["containerSlot"])
                for event in record.get("events", {}).values():
                    paths.update(event[k] for k in ("listPath", "handlerSlot") if k in event)
                for edits in record.get("regions", {}).values():
                    for edit in edits:
                        if edit["base"] == "record":
                            paths.add(edit["path"] or f"[{edit['start']}]")
                for point in platform["insertionPoints"][host]:
                    end = point["start"] + point["controlLength"]
                    if point["feature"] != key and any(int(p.split("]")[0][1:]) >= end for p in paths):
                        self.assertTrue(record.get("afterInsertion"), identity)

                if record["status"] in ("measured", "multi_slot"):
                    self.assertTrue(record.get("slotPaths"), identity)
                elif record["status"] == "measured_container":
                    self.assertTrue(record.get("containerSlot"), identity)
                else:
                    continue
                for feature in record["features"]:
                    cls, name = feature.split(".")
                    prior = reference.get(cls, {}).get(name, {})
                    if prior.get("hostKind") != host or prior.get("summary") != "measured_slot":
                        continue
                    compared += 1
                    if record["status"] == "measured_container":
                        parent = record["containerSlot"]
                        for slot in prior["slotPaths"]:
                            self.assertTrue(slot in (parent, parent + ".len") or slot.startswith(parent + "["),
                                            (identity, feature, slot, parent))
                    else:
                        self.assertCountEqual(record["slotPaths"], prior["slotPaths"], (identity, feature))
            self.assertEqual(compared, overlap, build)

    def test_partition(self):
        plan = rest.inventory()
        counts = Counter(row["group"] for row in plan.values())
        self.assertEqual(sum(counts.values()), 919)
        self.assertEqual(counts, {"phase0": 593, "A": 65, "B": 59, "C": 202})
        self.assertEqual(sum(r["account"] == "transient" for r in plan.values()), 26)
        self.assertTrue(all(r.get("reason") == "stage 2" for r in plan.values()
                            if r["account"] == "not_probed" and not r.get("elementName")))
        self.assertEqual(plan["DynamicListExtInfo.queryText"]["account"], "not_probed")
        self.assertEqual(plan["Form.baseForm"]["reason"], "stage 2")
        self.assertEqual(plan["Form.interfaceType"]["account"], "supplement")

    def test_measurement_identity_and_shapes(self):
        plan = rest.inventory()
        for cls in ("Addition", "Decoration", "FormField", "FormGroup"):
            row = plan[cls + ".type"]
            self.assertFalse(row["hosts"])
            self.assertIn("element name", row["reason"])
        cases = rest.generate(plan, "2.21", rest.domains())
        self.assertEqual(len(cases), len({(c.host, c.tag, c.control, c.variant) for c in cases}))
        self.assertEqual({c.key for c in cases if c.host == "Button" and c.tag == "TextColor"},
                         {"Button.textColor"})
        for feature, xml in {
                "AbstractFormAttribute.fillChecking": "<FillCheck>ShowError",
                "CheckBoxFieldExtInfo.equalElementsWidth": "<EqualItemsWidth>",
                "RadioButtonsFieldExtInfo.equalElementsWidth": "<EqualColumnsWidth>",
                "Decoration.formatted": '<Title formatted="true">',
                "PageGroupExtInfo.scrollOnCompress851": "<ScrollOnCompress>",
                "TableHolder.autoTable": "<Table ",
                "Table.complexSettingsViewMode": "<ComplexSettingsViewMode>Show",
        }.items():
            self.assertTrue(any(c.key == feature and xml in c.fragment for c in cases), feature)

    def test_concrete_ownership(self):
        plan = rest.inventory()
        rows = [dict(hostKind="Button", feature=k, label="color", xmlTag=plan[k]["xmlTag"],
                     modelType=plan[k]["modelType"], status="no_storage_change", xmlExport="omitted")
                for k in ("Decoration.textColor", "Button.textColor", "Decoration.autoMaxHeight")]
        props = {r["xmlTag"]: r for r in rest.assemble({}, rows, plan)["records"]}
        self.assertEqual(props["TextColor"]["features"], {"Button.textColor": "owner",
                                                         "Decoration.textColor": "alias"})
        self.assertEqual(props["AutoMaxHeight"]["features"]["Button.autoMaxHeight"], "owner")
        self.assertEqual(props["AutoMaxHeight"]["features"]["Decoration.autoMaxHeight"], "alias")
        self.assertEqual(props["AutoMaxHeight"]["feature"], "Button.autoMaxHeight")

    def test_geographical_owner_and_replay_key(self):
        plan = rest.inventory()
        trial, owner = "Decoration.height", "GeographicalMapFieldExtInfo.height"
        host = "GeographicalSchemaField"
        row = dict(hostKind=host, feature=trial, modelType="trial type", xmlTag="Height",
                   label="tall", status="measured", diffs=[dict(path="[1]", control="0", probe="9")])
        record, = rest.assemble({}, [row], plan)["records"]
        self.assertEqual(record["feature"], owner)
        self.assertEqual(record["modelType"], plan[owner]["modelType"])
        self.assertEqual(record["features"][owner], "owner")
        self.assertEqual(record["features"][trial], "alias")
        self.assertEqual(rest.sample([record]), {(host, trial)})

    def test_shared_hosts(self):
        plan = rest.inventory()
        hosts = {"Form", *(h for h, _, _ in rest.fo.CONTROL_KIND_TEMPLATES)}
        for key in ("Visible.visible", "Titled.title", "FormField.readOnly",
                    "DataItem.dataPath", "Decoration.shortcut"):
            self.assertEqual(set(plan[key]["hosts"]), hosts)


class DiffTests(unittest.TestCase):
    def test_middle_and_ambiguous(self):
        changes = rest.diff(["a", "b", "c"], ["a", "x", "y", "b", "c"])
        self.assertEqual(changes, [dict(path="", start=1, controlLength=0, probeLength=2,
                                       control="{}", probe="{x,y}", slide=[1, 1], kind="region")])
        repeated, = rest.diff(["a"], ["a", "a"])
        self.assertEqual(repeated["slide"], [0, 1])
        self.assertEqual(repeated["probe"], "{a}")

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
    def test_event_index_missing_scheduled_pair(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            (directory / "events").mkdir()
            rest.save(directory / "index.json", dict(pairs={"base": "original"}))
            rest.save(directory / "names.json", {"base": ["Group.width", "Pages", "width"]})
            path = directory / "events/index.json"
            names = {n: [rest.EVENT_NAME, "ChartField", n] for n in ("new", "reused")}
            pairs = {n: n for n in names}
            index = dict(base=rest.fo.sha256_file(directory / "index.json"), inputs=["new"],
                         names=names, pairs=pairs, noise={})
            rest.save(path, index)
            rest.collection_index(directory)
            del names["new"], pairs["new"]
            rest.save(path, index)
            with self.assertRaisesRegex(ValueError, "invalid event index"):
                rest.collection_index(directory)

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

    def test_a_stage_one_pair_keeps_its_fields(self):
        """A scene field appears in an archived case only where it is set."""
        case = rest.Case("Form.test", "Form", "String", "Test", "value", "<Test>A</Test>",
                         "<Form/>", "<Form><Test>A</Test></Form>")
        with tempfile.TemporaryDirectory() as tmp:
            archive = rest.Archive(Path(tmp))
            entry = archive.pair(case, None, None, None)
            # Exactly the fields a stage 1 pair had before the scenes existed.
            self.assertEqual(set(entry["case"]),
                             {"key", "host", "kind", "tag", "label", "fragment", "control",
                              "variant", "evidence", "alternatives", "selected"})
            # An archive that already holds the default fields is still read.
            old = dict(entry["case"], container="", bags=False, redact=(), cells=False)
            restored = archive.unpack(dict(entry, case=old))[0]
            self.assertEqual(restored, case)
            # A scene case keeps the fields it sets and drops the rest.
            scene = rest.replace(case, bags=True, anchor="[3][4]")
            inputs = archive.pair(scene, None, None, None)["case"]
            self.assertIs(inputs["bags"], True)
            self.assertEqual(inputs["anchor"], "[3][4]")
            self.assertNotIn("cells", inputs)
            self.assertNotIn("container", inputs)
            self.assertEqual(archive.unpack(dict(entry, case=inputs))[0], scene)

    def test_a_stage_one_report_has_no_bag_key_table(self):
        """Only a scene, or a proved bag, publishes the key to property table."""
        self.assertNotIn("bagKeyFeatures", rest.assemble({}, []))
        self.assertEqual(rest.assemble({}, [], None, "settings")["bagKeyFeatures"], {})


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
            host = row["hosts"][0]
            samples = [c for c in cases if c.tag == row["xmlTag"] and c.host == host]
            self.assertEqual(len({c.key for c in samples}), 1)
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

    @patch.object(rest, "event_names", return_value=("OnActivate", "Selection", "Drag", "DragEnd", "OnChange"))
    def test_event_retry_preserves_successes_and_refusals(self, _names):
        plan = {rest.EVENT_NAME: dict(hosts=["ChartField"], xmlTag="Events", modelType="Event",
                                      account="supplement")}
        cases = rest.generate(plan, "2.22", {})
        first, skipped, failed, refused, good = cases
        errors = {first.name: rest.NativeError("timeout", "stalled", "control"),
                  skipped.name: rest.HangGuard(first.host, "control"),
                  failed.name: rest.NativeError("export", "failed"), refused.name: "unknown element"}
        original = FakeIbcmd.run_batch
        def inject(session, forms):
            ok, bad = original(session, {n: xml for n, xml in forms.items() if n not in errors})
            bad.update({n: errors[n] for n in forms.keys() & errors.keys()})
            return ok, bad

        directory = self.work / self.spec.split(":")[0]
        archive = rest.Archive(directory)
        args = ["events", *self.native]
        with patch.object(rest, "inventory", return_value=plan), patch.object(FakeIbcmd, "run_batch", inject):
            with patch.object(rest, "generate", return_value=[first]):
                rest.main(["run", *self.native, "--platforms", self.spec])
            with patch("sys.stdout", new_callable=io.StringIO) as output:
                rest.main(args)
            before, _ = rest.collection_index(directory)
            evidence = archive.load(before["pairs"][first.name])[0]
            self.assertEqual(evidence["error"]["stage"], "timeout")
            self.assertIn("2 native errors, 1 skipped", output.getvalue().splitlines()[-1])
            with patch.object(rest, "open_session", side_effect=AssertionError):
                rest.main(args)
                rest.main([*args, "--retry-errors", "--plan-only"])
            errors.clear()
            errors[good.name] = rest.NativeError("export", "must not replace good evidence")
            errors[failed.name] = rest.NativeError("export", "still failing")
            def interrupt(path, value):
                if path == directory / "events/index.json":
                    raise InterruptedError
                save(path, value)

            save = rest.save
            with patch.object(rest, "save", interrupt), patch.object(rest, "paired", wraps=rest.paired) as paired:
                with self.assertRaises(InterruptedError):
                    rest.main([*args, "--retry-errors"])
                self.assertEqual(paired.call_args.args[1], [first, skipped, failed])
            with self.assertRaisesRegex(ValueError, "incomplete event"):
                rest.main(["build", *self.common])
            del errors[failed.name]
            with patch.object(rest, "paired", wraps=rest.paired) as paired:
                rest.main([*args, "--retry-errors"])
                self.assertEqual(paired.call_args.args[1], [failed])
            after, _ = rest.collection_index(directory)
            self.assertEqual(before["pairs"][good.name], after["pairs"][good.name])
            self.assertEqual(before["pairs"][refused.name], after["pairs"][refused.name])
            for case in (first, skipped, failed):
                self.assertNotIn("error", archive.load(after["pairs"][case.name])[0])
            with patch.object(rest, "open_session", side_effect=AssertionError):
                rest.main([*args, "--retry-errors"])

    @patch.object(rest, "event_names", return_value=("OnActivate", "Selection", "Drag", "DragEnd", "OnChange"))
    def test_retry_refuses_to_replace_the_event_base(self, _names):
        plan = {rest.EVENT_NAME: dict(hosts=["ChartField"], xmlTag="Events", modelType="Event",
                                      account="supplement")}
        cases = rest.generate(plan, "2.22", {})
        first, *_ = cases
        directory = self.work / self.spec.split(":")[0]
        events = directory / "events/index.json"
        manifest = self.work / "manifest.json"
        original = FakeIbcmd.run_batch
        errors = {first.name: rest.NativeError("export", "failed")}

        def stall(session, forms):
            ok, bad = original(session, {n: xml for n, xml in forms.items() if n not in errors})
            bad.update({n: errors[n] for n in forms.keys() & errors.keys()})
            return ok, bad

        def refuse(command):
            calls = []
            with patch.object(rest, "inventory", return_value=plan), \
                    patch.object(FakeIbcmd, "run_batch", lambda *args: calls.append(args)), \
                    patch.object(rest, "open_session", side_effect=AssertionError):
                with self.assertRaisesRegex(ValueError, "move .*events away") as caught:
                    rest.main(command)
            self.assertIn(self.spec.split(":")[0], str(caught.exception))
            self.assertEqual(calls, [])

        with patch.object(rest, "inventory", return_value=plan), patch.object(FakeIbcmd, "run_batch", stall):
            rest.main(["run", *self.native, "--platforms", self.spec])
            index = (directory / "index.json").read_bytes()
            # Every run below generates the same cases; only the native error differs.
            self.assertEqual(set(rest.read(directory / "names.json")), {c.name for c in cases})
            errors.clear()
            with patch("sys.stdout", new_callable=io.StringIO):
                rest.main(["events", *self.native, "--retry-errors"])
        collected = events.read_bytes()
        self.assertEqual((directory / "index.json").read_bytes(), index)
        command = ["run", *self.native, "--platforms", self.spec]
        refuse([*command, "--retry-errors"])
        self.assertEqual((directory / "index.json").read_bytes(), index)
        self.assertEqual(events.read_bytes(), collected)
        # Without the flag the failed pair is reused, so both indexes stay as they are.
        with patch.object(rest, "inventory", return_value=plan):
            rest.main(command)
        self.assertEqual((directory / "index.json").read_bytes(), index)
        self.assertEqual(events.read_bytes(), collected)
        rest.collection_index(directory)
        # A refused run writes nothing, a missing manifest included.
        manifest.rename(manifest.with_name("manifest.saved"))
        refuse([*command, "--retry-errors"])
        self.assertFalse(manifest.exists())
        self.assertFalse(manifest.with_suffix(".partial").exists())
        manifest.with_name("manifest.saved").rename(manifest)
        # An interrupted first collection leaves a schedule without an index.
        rest.save(events.with_name("schedule.json"), {})
        events.rename(events.with_name("index.saved"))
        refuse([*command, "--retry-errors"])
        events.with_name("index.saved").rename(events)
        # Another batch size does not match the checkpoints: nothing is written.
        manifest.rename(manifest.with_name("manifest.saved"))
        names = (directory / "names.json").read_bytes()
        with patch.object(rest, "inventory", return_value=plan), \
                patch.object(rest, "open_session", side_effect=AssertionError):
            with self.assertRaisesRegex(ValueError, "checkpoint inputs changed"):
                rest.main([*command, "--batch-size", "2"])
        self.assertFalse(manifest.exists())
        self.assertEqual((directory / "names.json").read_bytes(), names)
        manifest.with_name("manifest.saved").rename(manifest)
        # The digest covers the bytes, so another line ending is a replacement.
        crlf = index.replace(b"\n", b"\r\n")
        (directory / "index.json").write_bytes(crlf)
        rest.save(events, dict(rest.read(events), base=rest.fo.sha256_file(directory / "index.json")))
        updated = events.read_bytes()
        refuse(command)
        self.assertEqual((directory / "index.json").read_bytes(), crlf)
        self.assertEqual(events.read_bytes(), updated)

    def test_retry_keeps_an_unchanged_base_index(self):
        rest.main(["run", *self.native, "--platforms", self.spec])
        directory = self.work / self.spec.split(":")[0]
        index = (directory / "index.json").read_bytes()
        # A genuine event collection needs a missing pair, or a failed one with
        # --retry-errors, so record a readable index by hand here.
        events = directory / "events"
        events.mkdir()
        rest.save(events / "index.json", dict(base=rest.fo.sha256_file(directory / "index.json"),
                                              sources={}, inputs=["OnChange"], noise={},
                                              names={"OnChange": [rest.EVENT_NAME, "ChartField", "OnChange"]},
                                              pairs={"OnChange": "0" * 64}))
        rest.collection_index(directory)
        rest.main(["run", *self.native, "--platforms", self.spec, "--retry-errors"])
        self.assertEqual((directory / "index.json").read_bytes(), index)
        rest.collection_index(directory)

    def test_changed_collector_rejected(self):
        args = ["run", *self.native, "--platforms", self.spec]
        rest.main(args)
        file = self.work / "manifest.json"
        meta = rest.read(file)
        for source in ("form_oracle.py", "form_oracle_rest.py"):
            rest.save(file, dict(meta, sources={**meta["sources"], source: "0" * 64}))
            with self.assertRaisesRegex(ValueError, "different inputs"):
                rest.main(args)

    def test_protect_work_and_output(self):
        for cmd in (["build", *self.common], ["verify", *self.native]):
            with self.assertRaises(ValueError):
                rest.main(cmd)
            self.assertFalse(self.work.exists())
        rest.main(["run", *self.native, "--platforms", self.spec])
        out = self.work.parent / "other"
        fresh = out.parent / "results" / "fresh"
        rest.main(["build", *self.common, "--out", str(fresh)])
        self.assertTrue((fresh / "summary.md").is_file())
        self.assertFalse((fresh / rest.MARKER).exists())
        missing = out.parent / "missing"
        with self.assertRaises(ValueError):
            rest.main(["build", "--work", str(self.work), str(missing), "--out", str(missing)])
        self.assertFalse(missing.exists())
        args = ["build", *self.common, "--out", str(out)]
        rest.prepare(out, 0)
        with self.assertRaises(ValueError):
            rest.main(args)
        self.assertEqual(list(out.iterdir()), [out / rest.MARKER])

    def test_scene_build_refuses_a_stage_one_report(self):
        rest.main(["run", *self.native, "--platforms", self.spec])
        out = self.work.parent / "out"
        rest.main(["build", *self.common, "--out", str(out)])
        stage1 = next(out.glob("form-oracle-rest-*.json"))
        before = stage1.read_bytes()
        # The collection claims a scene, but the directory holds stage 1 reports.
        manifest = self.work / "manifest.json"
        rest.save(manifest, dict(rest.read(manifest), scene="settings"))
        with self.assertRaisesRegex(ValueError, "stage 1"):
            rest.main(["build", *self.common, "--out", str(out)])
        self.assertEqual(stage1.read_bytes(), before)
        self.assertEqual(sorted(p.name for p in out.iterdir()),
                         sorted(["manifest.json", "summary.md", stage1.name,
                                 next(out.glob("slim-*.json")).name]))

    def test_build_refuses_two_collections_of_different_scenes(self):
        """One build publishes one scene: a second collection is not mixed in."""
        rest.main(["run", *self.native, "--platforms", self.spec])
        other = self.work.parent / "other"
        rest.main(["run", "--work", str(other), "--ibcmd-root", str(self.work.parent),
                   "--min-free-gb", "0", "--platforms", self.spec])
        manifest = other / "manifest.json"
        rest.save(manifest, dict(rest.read(manifest), scene="values"))
        out = self.work.parent / "mixed"
        with self.assertRaisesRegex(ValueError, "not of stage 1"):
            rest.main(["build", "--work", str(self.work), str(other), "--out", str(out)])
        self.assertFalse(out.exists())

    def test_build_refuses_a_directory_of_another_scene(self):
        """A directory says whose reports it holds, not only by their names."""
        rest.main(["run", *self.native, "--platforms", self.spec])
        out = self.work.parent / "out"
        rest.main(["build", *self.common, "--out", str(out)])
        # The same reports under another build: no name collides with the
        # build below, the directory still belongs to stage 1.
        version = self.spec.split(":")[0]
        older = "8.3.27.2214"
        next(out.glob("form-oracle-rest-*.json")).rename(out / f"form-oracle-rest-{older}.json")
        next(out.glob("slim-*.json")).rename(out / f"slim-{older}.json")
        self.assertFalse((out / f"form-oracle-rest-{version}.json").exists())
        manifest = self.work / "manifest.json"
        rest.save(manifest, dict(rest.read(manifest), scene="values"))
        before = {p.name: p.read_bytes() for p in out.iterdir()}
        with self.assertRaisesRegex(ValueError, "stage 1"):
            rest.main(["build", *self.common, "--out", str(out)])
        self.assertEqual({p.name: p.read_bytes() for p in out.iterdir()}, before)

    def test_build_reads_the_scene_of_several_collections(self):
        """A build of several collections lists their manifests."""
        rest.main(["run", *self.native, "--platforms", self.spec])
        out = self.work.parent / "out"
        out.mkdir()
        rest.save(out / "manifest.json", dict(collections=[dict(scene="values")] * 2))
        before = (out / "manifest.json").read_bytes()
        with self.assertRaisesRegex(ValueError, "reports of values, not of stage 1"):
            rest.main(["build", *self.common, "--out", str(out)])
        self.assertEqual((out / "manifest.json").read_bytes(), before)
        rest.save(out / "manifest.json", dict(collections=[{}, {}]))
        rest.main(["build", *self.common, "--out", str(out)])

    def test_failed_host_checks_are_local(self):
        refused, stalled = "RowActionsPanel", "SelectedItemsActionsPanel"
        rest.inventory()["Visible.visible"]["hosts"].extend([refused, stalled])
        args = ["run", *self.native, "--platforms", self.spec]
        original = FakeIbcmd.run_batch
        calls = []

        def check(session, forms):
            if refused in forms or stalled in forms:
                calls.append(set(forms))
                return {}, {refused: "unknown element", stalled: rest.NativeError("timeout", "stalled")}
            return original(session, forms)

        with patch.object(FakeIbcmd, "run_batch", check):
            rest.main(args)
            rest.main(args)
        self.assertEqual(calls, [{refused, stalled}])
        rest.main(["build", *self.common])
        platform, = rest.read(next(self.work.glob("slim-*.json")))["platforms"]
        checks = {r["hostKind"]: r for r in platform["records"] if r.get("hostCheck")}
        self.assertEqual(checks[refused]["status"], "control_refused")
        self.assertEqual(checks[refused]["reasonClass"], "unknown property")
        self.assertEqual(checks[stalled]["status"], "native_error")
        self.assertEqual(checks[stalled]["stage"], "timeout")
        self.assertEqual(checks[stalled]["hungSide"], "control")
        self.assertEqual(platform["probeCount"], 28)
        self.assertTrue(platform["stats"]["measured"])
        def recover(session, forms):
            self.assertFalse(any("<Button " in xml for xml in forms.values()))
            return original(session, forms)

        with patch.object(FakeIbcmd, "run_batch", recover):
            rest.main([*args, "--retry-errors"])
        rest.main(["build", *self.common])
        platform, = rest.read(next(self.work.glob("slim-*.json")))["platforms"]
        self.assertTrue(any(r["hostKind"] == stalled and r.get("feature") for r in platform["records"]))

    def test_dropped_host_once(self):
        host = "RowActionsPanel"
        seen = []
        original = FakeIbcmd.attempt
        def drop(session, directory, forms):
            dropped = {n for n, xml in forms.items() if "<RowActionsPanel " in xml}
            seen.extend(dropped)
            output, error = original(session, directory, {n: x for n, x in forms.items() if n not in dropped})
            output.update({n: dict(raw_body="{r,{empty}}", exported_xml="<Form/>") for n in dropped})
            return output, error
        plan = rest.inventory()
        plan["Visible.visible"]["hosts"].append(host)
        args = ["run", *self.native, "--platforms", self.spec]
        with patch.object(FakeIbcmd, "attempt", drop):
            rest.main(args)
            rest.main(args)
        self.assertEqual(len(seen), 1)
        rest.main(["build", *self.common])
        file, = self.work.glob("slim-*.json")
        platform, = rest.read(file)["platforms"]
        check, = [r for r in platform["records"] if r["hostKind"] == host]
        self.assertEqual(check["status"], "host_not_stored")

    def test_reconstruct_checks_case_and_recomputes_noise(self):
        rest.main(["run", *self.native, "--platforms", self.spec])
        directory = self.work / self.spec.split(":")[0]
        archive = rest.Archive(directory)
        index = rest.read(directory / "index.json")
        noise = archive.load(index["noise"])
        noise["Button"]["paths"] = ["poison"]
        index["noise"] = archive.put(noise)
        rest.save(directory / "index.json", index)
        _, rebuilt, _ = rest.reconstruct(directory)
        self.assertNotIn("poison", rebuilt["Button"]["paths"])
        names = rest.read(directory / "names.json")
        key = next(iter(names))
        names["wrong"] = names.pop(key)
        index["pairs"]["wrong"] = index["pairs"].pop(key)
        rest.save(directory / "names.json", names)
        rest.save(directory / "index.json", index)
        with self.assertRaisesRegex(ValueError, "mismatched"):
            rest.reconstruct(directory)

    def test_portable_build(self):
        rest.main(["run", *self.native, "--platforms", self.spec])
        copy = self.work.parent / "copy"
        out = self.work.parent / "out"
        out.mkdir()
        rest.shutil.copytree(self.work, copy)
        directory = copy / self.spec.split(":")[0]
        file = directory / "0.json"
        rows = rest.read(file)
        for row in rows:
            row["status"] = "poisoned"
        rest.save(file, rows)
        args = ["build", "--work", str(copy), "--out", str(out)]
        with patch.object(rest, "generate", side_effect=AssertionError), \
                patch.object(rest, "measure", wraps=rest.measure) as measure, \
                patch.object(rest, "sources", return_value={"reader": "updated"}):
            self.assertEqual(rest.main(args), 0)
            self.assertGreaterEqual(measure.call_count, len(rows))
            rebuilt = rest.read(out / "manifest.json")
            self.assertEqual(rebuilt["builder"], {"reader": "updated"})
            self.assertEqual(rebuilt["sources"], rest.read(copy / "manifest.json")["sources"])
            file, = out.glob("form-oracle-rest-*.json")
            self.assertNotIn("poisoned", file.read_text())
            slim, = out.glob("slim-*.json")
            self.assertNotIn('"probes":', slim.read_text())
            self.assertNotIn('"attempts":', slim.read_text())
            self.assertEqual(rest.read(slim)["platforms"][0]["stats"],
                             rest.read(file)["platforms"][0]["stats"])
            self.assertFalse((copy / "summary.md").exists())
            before = file.read_bytes()
            rest.main(args)
            self.assertEqual(before, file.read_bytes())
        evidence = rest.Archive(directory)
        entry = evidence.load(rows[0]["evidence"])[-1]
        digest = entry["control"]["raw_body"]
        self.assertEqual(digest, rows[0]["controlBodySha256"])
        evidence.blob(digest).write_bytes(rest.gzip.compress(b"altered", mtime=0))
        with self.assertRaisesRegex(ValueError, "digest"):
            rest.main(args)

    def test_verify_literal_rejection_in_context(self):
        original = FakeIbcmd.attempt
        def selective(session, directory, forms):
            for name, xml in forms.items():
                if "<Representation>Fifth</Representation>" in xml:
                    return {}, (f"CommonForms/{name}/Ext/Form.xml " +
                                "Несоответствие свойства и элемента данных XDTO: Свойство: 'Representation'")
            return original(session, directory, forms)
        with patch.object(FakeIbcmd, "attempt", selective):
            rest.main(["run", *self.native, "--platforms", self.spec])
            rest.main(["build", *self.common])
            self.assertEqual(rest.main(["verify", *self.native]), 0)

    def test_verify_partial(self):
        rest.main(["run", *self.native, "--platforms", self.spec])
        rest.main(["build", *self.common])
        original = FakeIbcmd.attempt
        def counted(session, directory, forms):
            session.check_budget()
            session.calls += 1
            rest.save(session.counter, session.previous + session.calls)
            return original(session, directory, forms)
        counter = self.work / self.spec.split(":")[0] / "calls.json"
        rest.save(counter, 3)
        with patch.object(FakeIbcmd, "attempt", counted):
            for _ in range(2):
                self.assertEqual(rest.main(["verify", *self.native]), 1)
                check, = rest.read(self.work / "verify.json")
                self.assertEqual(check["probes"], 1)
                self.assertTrue(check["skipped"])
                self.assertEqual(check["differences"], [])
                self.assertEqual(check["planned"], 1 + len(check["skipped"]))
            rest.save(counter, 200)
            self.assertEqual(rest.main(["verify", *self.native]), 0)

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
        self.assertEqual(width["status"], "measured_container")
        self.assertEqual(width["containerSlot"], "[2][1]")
        self.assertEqual(width["containerControl"], "{left,right}")
        self.assertEqual(width["containerValues"]["7"], "{left,extra,right}")
        self.assertEqual(width["probes"]["7"]["status"], "region")
        self.assertNotIn("slotPaths", width)
        self.assertEqual(width["regionPaths"], [])
        self.assertEqual(width["probes"]["7"]["diffs"], [
            dict(path="[2][1]", start=1, controlLength=0, probeLength=1,
                 control="{}", probe="{extra}", slide=[1, 1], kind="region")])
        self.assertEqual(props["Button", "Visible.visible"]["slotPaths"], ["[2][4]"])
        self.assertEqual(props["Button", "Button.commandName"]["slotPaths"], ["[2][3]"])
        self.assertEqual(props["Button", "Button.representation"]["slotPaths"], ["[2][5]"])
        self.assertEqual(rest.main(["verify", *self.native]), 0)

    def test_per_build_controls(self):
        other = "8.5.4." + "8888"
        root = Path(self.native[self.native.index("--ibcmd-root") + 1])
        exe = root / other / "bin/ibcmd.exe"
        exe.parent.mkdir(parents=True)
        exe.write_bytes(b"writer")
        rest.main(["run", *self.native, "--platforms", self.spec, other + ":2.22"])
        rest.main(["build", *self.common])
        files = sorted(self.work.glob("form-oracle-rest-*.json"))
        self.assertEqual(len(files), 2)
        for file in files:
            report = rest.read(file)
            platform, = report["platforms"]
            self.assertEqual(file.name, "form-oracle-rest-" + platform["platform"] + ".json")
            self.assertIn("ButtonRepresentation", report["enumSources"])
            for record in platform["records"]:
                for row in record["probes"].values():
                    self.assertNotIn("context", row)
                    digest = row["controlSha256"]
                    self.assertEqual(rest.fo.sha256_text(report["controls"][digest]), digest)
            self.assertEqual(file.read_bytes().count(b"<?xml"), len(report["controls"]))

    def test_verify_resume(self):
        rest.main(["run", *self.native, "--platforms", self.spec])
        rest.main(["build", *self.common])
        original = rest.paired
        done = []
        def interrupted(session, cases):
            if len(done) == 2:
                raise InterruptedError()
            done.append(cases[0].name)
            yield from original(session, cases)
        with patch.object(rest, "paired", interrupted), self.assertRaises(InterruptedError):
            rest.main(["verify", *self.native])
        with patch.object(rest, "paired", wraps=original) as replay:
            self.assertEqual(rest.main(["verify", *self.native]), 0)
            self.assertTrue(replay.called)
            self.assertFalse(set(done) & {call.args[1][0].name for call in replay.call_args_list})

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
        self.assertGreaterEqual(sum(r["summary"] != "rejected_by_platform" for r in selected.values()), 60)
        self.assertTrue(any(r["summary"] == "rejected_by_platform" for r in selected.values()))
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
    def test_host_events(self):
        plan = {k: v for k, v in rest.inventory().items() if v["xmlTag"] == "Events"}
        cases = rest.generate(plan, "2.21", {})
        registry = rest.ROOT / "crates/ibcmd-format-schema/src/form_events.rs"
        table = registry.read_text().split("pub const FORM_EVENT_UUIDS:")[1].split("];")[0]
        registered = re.findall(r'\(\s*"(\w+)",\s*"[^"]*",\s*"([\w-]+)"', table)
        self.assertGreater(len(registered), 150)
        original = {
            "Pages": {"OnCurrentPageChange"}, "UsualGroup": {"Click"},
            "CheckBoxField": {"OnChange"}, "Table": {"OnChange", "OnActivateRow"},
            "CalendarField": {"OnChange", "Selection"}, "LabelDecoration": {"Click", "URLProcessing"},
            "PictureDecoration": {"Click", "Drag"}, "HTMLDocumentField": {"OnChange", "DocumentComplete"},
            "ChartField": {"OnActivate", "Selection"}, "InputField": {"OnChange", "StartChoice"},
        }
        for host in rest.HOSTS:
            expected = set(rest.HOST_EVENTS.get(host, ("OnChange", "StartChoice", "Click", "Selection")))
            expected.update(original.get(host, ()))
            if host == "Button":
                expected = {"Click", "BeforeExecution", "AfterExecution"}
            if rest.HOST_GROUP.get(host) == "Field":
                expected.add("OnChange")
            expected.update(n for h, n in registered if h == host)
            pairs = []
            for case in cases:
                if case.host != host:
                    continue
                def bindings(xml):
                    node = rest.target(rest.ET.fromstring(xml), host)
                    return [(x.get("name"), x.text) for x in node.findall("{*}Events/{*}Event")]
                before, after = bindings(case.control), bindings(case.variant)
                self.assertEqual(len(after), 1)
                name, value = after[0]
                if before:
                    self.assertEqual(before, [(name, "HandleA")])
                    self.assertEqual(value, "HandleB")
                pairs.append((name, bool(before)))
            self.assertCountEqual(pairs, [(n, change) for n in expected for change in (False, True)], host)

    def test_unknown_host_event_reason(self):
        plan = rest.inventory()
        key = "EventHandler.event"
        cases = rest.generate({key: dict(plan[key], hosts=["Popup"])}, "2.21", {})
        rows = [dict(hostKind=c.host, feature=c.key, label=c.label, xml=c.fragment,
                     modelType=c.kind, xmlTag=c.tag, status="no_storage_change", xmlExport="omitted",
                     eventNames=rest.event_inputs(c)) for c in cases]
        record = rest.summarize(rows)
        self.assertIn("event names tried", record["reason"])
        for name in ("OnChange", "StartChoice", "Click", "Selection"):
            self.assertIn(name, record["reason"])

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
                    self.assertIn('type="xs:string">Item</Value>', c.control)
            elif c.key == "EventHandler.event":
                self.assertNotIn("<Event", c.control)
                self.assertIn("<Event name=", c.variant)
            else:
                self.assertIn("<Event name=", c.control)
            self.assertNotEqual(c.control, c.variant)


class BodyTests(unittest.TestCase):
    def row(self, before, after, host="Form", label="Alpha"):
        xml = rest.render("Fake.value", host, "2.22", "Value", "String", "")
        case = rest.Case("Fake.value", host, "String", "Value", label,
                         f"<Value>{label}</Value>", xml, xml)
        def output(body):
            return dict(raw_body=body, exported_xml=xml)
        return rest.measure(case, output(before), output(after), None)

    def test_whole_body(self):
        a = '{rev,{bag,{41,"ProbeTarget",a}},module,{tail}}'
        b = a.replace("tail", "other")
        for host in ("Form", "InputField"):
            row = self.row(a, b, host)
            self.assertEqual(row["status"], "ambiguous")
            self.assertEqual(row["outsideRecord"], [dict(path="[3][0]", control="tail", probe="other")])
            self.assertEqual(row["diffs"], [])
            self.assertEqual(rest.summarize([row])["status"], "ambiguous")
            both = self.row(a, b.replace(",a}", ",b}"), host)
            self.assertEqual(both["outsideRecord"], row["outsideRecord"])
            self.assertEqual(both["diffs"][0]["path"], "[1][2]" if host == "Form" else "[2]")

    def test_record_shapes(self):
        guid = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
        for host, prefix in (("Attribute", "r,{41},0"), ("Column", "r,41,0"),
                             ("Command", "r,{41," + guid + "}"), ("Parameter", "r"),
                             ("InputField", "r,{41," + guid + "},0")):
            ident = None if host == "Parameter" else "41"
            raw = '{' + prefix + ',"ProbeTarget",{"Pattern",{"S"}},0}'
            record = rest.fo.parse_brace_ast(raw)
            self.assertIs(rest.locate([[rest.fo.BraceString("ProbeTarget")], record], host, ident), record)
            with self.assertRaisesRegex(rest.Uncertain, "not found"):
                rest.locate([], host, ident)
            with self.assertRaisesRegex(rest.Uncertain, "multiple"):
                rest.locate([record, record], host, ident)
        with self.assertRaises(rest.Uncertain):
            rest.locate(rest.fo.parse_brace_ast('{9,{99},41,"ProbeTarget"}'), "Attribute", "41")

    def test_no_alignment_guess(self):
        for before, after, start in (("1,0", '1,1,{"en","Alpha"}', 1),
                                     ("0", "1,g,h", 0), ("0", '1,0,"x"', 0)):
            row = self.row("{r,{{" + before + "},fixed}}", "{r,{{" + after + "},fixed}}")
            self.assertEqual(row["status"], "region")
            change, = row["diffs"]
            self.assertEqual((change["path"], change["start"], change["controlLength"],
                              change["probeLength"]), ("[0]", start, 1, 3 if not start else 2))
            self.assertEqual(rest.summarize([row])["regionPaths"], [])

    def test_marker_requires_unique_confirmation(self):
        rows = [self.row("{r,{a,{l,r},z}}", '{r,{a,{l,{x,"' + label + '"},r},z}}', label=label)
                for label in ("Alpha", "Bravo")]
        self.assertEqual(rest.summarize(rows[:1])["regionPaths"], [])
        summary = rest.summarize(rows)
        self.assertEqual(summary["regionPaths"], ["[1][1][1]"])
        self.assertEqual(summary["wireValuesByPath"]["[1][1][1]"],
                         {"Alpha": '"Alpha"', "Bravo": '"Bravo"'})
        duplicate = self.row("{r,{a,{l,r},z}}", '{r,{a,{l,{"Bravo","Bravo"},r},z}}', label="Bravo")
        self.assertNotIn("marker", duplicate["diffs"][0])
        self.assertEqual(rest.summarize([rows[0], duplicate])["regionPaths"], [])

    def test_long_paths_after_insertion(self):
        a = "{r,{{l,r},{" + ",".join(["a"] * 40) + "}}}"
        b = "{r,{{l,x,r},{" + ",".join(["b"] * 40) + "}}}"
        row = self.row(a, b)
        self.assertEqual([d["path"] for d in row["diffs"]],
                         ["[0]"] + [f"[1][{i}]" for i in range(40)])
        self.assertEqual(rest.summarize([row])["regionPaths"], sorted(
            f"[1][{i}]" for i in range(40)))

    def test_ambiguous_never_published(self):
        row = self.row('{r,{{41,"ProbeTarget",a}}}', '{r,{{41,"ProbeTarget",b},{41,"ProbeTarget",c}}}',
                       "InputField")
        self.assertEqual(row["status"], "ambiguous")
        summary = rest.summarize([row])
        self.assertEqual(summary["status"], "ambiguous")
        self.assertNotIn("summary", summary)

    def test_counter_and_marker(self):
        for literals in (("73", "91"), (str(rest.uuid.uuid4()), str(rest.uuid.uuid4()))):
            rows = [self.row("{r,{{0}}}", "{r,{{1," + token + "}}}", label=token)
                    for token in literals]
            self.assertEqual(rest.summarize(rows)["regionPaths"], ["[0][1]"])

    def test_collections(self):
        keys = {"Form.attributes": "Attribute", "Form.parameters": "Parameter",
                "Form.formCommands": "Command", "InputFieldExtInfo.choiceList": "Item",
                "InputFieldExtInfo.choiceParameterLinks": "Link", "FormAttribute.columns": "Column",
                "EventHandlerContainer.handlers": "Event", "Titled.title": "item"}
        plan = {k: dict(v, hosts=v["hosts"][:1]) for k, v in rest.inventory().items() if k in keys}
        cases = rest.generate(plan, "2.22", rest.domains())
        for key, node in keys.items():
            with self.subTest(key=key):
                def count(xml):
                    return sum(x.tag.split("}")[-1] == node for x in rest.ET.fromstring(xml).iter())
                sizes = {count(xml) for c in cases if c.key == key for xml in (c.control, c.variant)}
                self.assertEqual(sizes, {0, 1} if node == "Event" else {0, 1, 2})


class XmlTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan = rest.inventory()
        cls.enums = rest.domains()

    def one(self, key, host=None):
        row = self.plan[key]
        return rest.generate({key: dict(row, hosts=[host or row["hosts"][0]])}, "2.22", self.enums)[0]

    def test_diagnostic(self):
        drive = "Q:"
        for path in (rf"{drive}\work dir\CommonForms\Probe\Ext\Form.xml",
                     r"\\server\share name\Form.xml", "file:" + "/" * 3 + "root with spaces/Configuration.xml"):
            self.assertEqual(rest.diagnostic(path + ":7:12 unknown property Widget"),
                             "<path>:7:12 unknown property Widget")
        for message, reason in (("unknown property Widget", "unknown property"),
                                ("invalid value 17", "bad value"),
                                ("unresolved reference Owner", "unresolved reference"),
                                ("unexpected", "other")):
            self.assertEqual(rest.reason_class(message), reason)

    def test_a_directory_before_prose_keeps_the_prose(self):
        """A path with no known extension ends where its own name ends."""
        message = r"[ERROR] C:\work\src invalid value"
        self.assertEqual(rest.diagnostic(message), "[ERROR] <path> invalid value")
        self.assertEqual(rest.reason_class(rest.diagnostic(message)), "bad value")
        # A directory with spaces still loses its path: at a position, at the
        # end of a line and before a quote.
        path = "Q:" + r"\Probe Account\work\src"
        for text, expected in (("[INFO] " + path, "[INFO] <path>"),
                               ("[ERROR] file: " + path + ":7 invalid value",
                                "[ERROR] file: <path>:7 invalid value"),
                               ('[INFO] importing "' + path + '" now',
                                '[INFO] importing "<path>" now')):
            self.assertEqual(rest.diagnostic(text), expected)
        # A share, a URI and a directory whose last name holds a space lose
        # the private part and keep the words after the path.
        for text, expected in (
                (r"[ERROR] \\srv\share\alice\db refused", "[ERROR] <path> refused"),
                ("[ERROR] file:" + "/" * 3 + "C:/Users/alice/db refused",
                 "[ERROR] <path> refused"),
                (r"[ERROR] C:\work.log\alice\db\Form.xml:7 refused", "[ERROR] <path>:7 refused"),
                (r"[ERROR] C:\Users\alice\My Work", "[ERROR] <path> Work")):
            with self.subTest(text=text):
                self.assertEqual(rest.diagnostic(text), expected)
        # A directory name that reads like a reason does not classify the entry.
        reason = r"[ERROR] C:\invalid\db XML parse error"
        self.assertEqual(rest.diagnostic(reason), "[ERROR] <path> XML parse error")
        self.assertEqual(rest.reason_class(rest.diagnostic(reason)), "other")

    def test_shapes(self):
        for key, expected in {
            "FormItem.displayImportance": 'DisplayImportance="',
            "FormAttribute.main": "<MainAttribute>",
            "FormCommand.modifiesStoredData": "<ModifiesSavedData>",
            "FormAttribute.notDefaultUseAlwaysAttributes": "<UseAlways><Field>ProbeTarget.",
            "FormAttribute.settingsSavedData": "<Save><Field>ProbeTarget.",
            "FormAttributeAdditionalColumns.tablePath": '<AdditionalColumns table="ProbeTarget.',
            "FormCommand.functionalOptions": "<Item>FunctionalOption.",
            "InputFieldExtInfo.choiceParameters": '<app:item name="Filter.Owner"><app:value',
            "InputFieldExtInfo.choiceList": '<xr:CheckState>0</xr:CheckState><xr:Value xsi:type="FormChoiceListDesTimeValue">',
            "InputFieldExtInfo.choiceParameterLinks": '<xr:DataPath xsi:type="xs:string">',
        }.items():
            with self.subTest(key=key):
                c = self.one(key)
                self.assertIn(expected, c.variant)
                self.assertEqual(c.evidence, "repository")
        for key in ("Form.parameters", "FormParameter.comment"):
            self.assertNotRegex(self.one(key).variant, r"<Parameter [^>]*id=")

    def test_type_namespaces(self):
        for host, name in (("PictureField", "v8ui:Picture"), ("ChartField", "chart:Chart"),
                           ("SpreadSheetDocumentField", "mxl:SpreadsheetDocument")):
            xml = self.one("DataItem.dataPath", host).control
            self.assertIn(">" + name + "<", xml)
            self.assertIn("xmlns:" + name.split(":")[0] + "=", xml)

    def test_options_metadata(self):
        case = self.one("FormCommand.functionalOptions")
        with tempfile.TemporaryDirectory() as work:
            session = rest.Native(rest.profile("8.5.4." + "9999:2.22", Path(work)), Path(work), 0, 1)
            try:
                for index, xml in enumerate((case.control, case.variant)):
                    src = Path(work) / str(index)
                    session._write_config_tree(src, {"Test": (str(rest.uuid.uuid4()), xml)})
                    for name in ("OptionA", "OptionB"):
                        self.assertIn(f"<FunctionalOption>{name}</FunctionalOption>",
                                      (src / "Configuration.xml").read_text(encoding="utf-8-sig"))
                        option = rest.ET.parse(src / "FunctionalOptions" / (name + ".xml"))
                        constant = option.findtext(".//{*}Location").split(".")[1]
                        self.assertTrue((src / "Constants" / (constant + ".xml")).exists())
            finally:
                session.close()

    def test_bad_control_isolated(self):
        cases = [self.one("InputFieldExtInfo.choiceParameterLinks"), self.one("InputFieldExtInfo.choiceButton")]
        session = Mock()
        def batch(forms):
            return ({n: dict(raw_body='{r,{{41,"ProbeTarget",a}}}', exported_xml=xml)
                     for n, xml in forms.items() if "SourceA" not in xml},
                    {n: "unresolved reference SourceA" for n, xml in forms.items() if "SourceA" in xml})
        session.run_batch.side_effect = batch
        bad, ok = rest.paired(session, cases)
        self.assertEqual(rest.summarize([bad])["status"], "control_refused")
        self.assertEqual(bad["reasonClass"], "unresolved reference")
        self.assertEqual(ok["status"], "no_storage_change")
        self.assertNotIn("SourceA", self.one("InputFieldExtInfo.typeLink").control)
        self.assertNotIn("DataA", self.one("InputFieldExtInfo.choiceParameters").control)

    def test_candidate_fallback(self):
        c = self.one("Form.interfaceType")
        session = Mock()
        def batch(forms):
            return {n: dict(raw_body="{r,{bag}}", exported_xml=xml if xml != c.variant else c.control)
                    for n, xml in forms.items()}, {}
        session.run_batch.side_effect = batch
        row, = rest.paired(session, [c])
        self.assertEqual(row["xmlExport"], "present")
        self.assertEqual(row["shapeEvidence"], "candidate")
        self.assertEqual(len(row["attempts"]), 2)
        self.assertNotEqual(row["xml"], c.fragment)
        def reject(forms):
            if c.control in forms.values():
                return batch(forms)
            return {}, {n: "unknown property " + str(len(xml)) for n, xml in forms.items()}
        session.run_batch.side_effect = reject
        row, = rest.paired(session, [c])
        summary = rest.summarize([row])
        self.assertEqual((summary["status"], summary["reason"]), ("not_probed", "no accepted XML shape"))
        self.assertGreaterEqual(len(row["attempts"]), 2)
        self.assertTrue(all("unknown property" in a["message"] for a in row["attempts"]))

    def test_normalization(self):
        c = self.one("Button.representation")
        def item(value, xml):
            return dict(raw_body='{r,{{41,"ProbeTarget",' + value + '}}}', exported_xml=xml)
        row = rest.measure(c, item("a", c.control),
                           item("b", c.variant.replace(c.fragment, "<Representation>Canonical</Representation>")), None)
        summary = rest.summarize([row])
        self.assertNotIn(c.label[5:], summary["enumMap"])
        self.assertEqual(row["normalized"], {c.label[5:]: "Canonical"})

    def test_distinct_rendered_values(self):
        for kind in ("Color", "Font", "Picture", "Border"):
            with self.subTest(kind=kind):
                self.assertGreaterEqual(len({xml for _, xml in rest.scalar("Test", kind, {})}), 2)


class ProcessTests(unittest.TestCase):
    def setUp(self):
        self.new_session()

    def new_session(self):
        temp = tempfile.TemporaryDirectory(prefix="oracle test ")
        self.addCleanup(temp.cleanup)
        profile = rest.profile("8.5.4." + "9999:2.22", Path(temp.name))
        self.session = rest.Native(rest.replace(profile, ibcmd_path=sys.executable), Path(temp.name), 0, 3)
        self.addCleanup(self.session.close)
        script = Path(__file__).with_name("fake_form_ibcmd.py").resolve()
        self.session.executable = [sys.executable, script]
        self.xml = rest.fo.wrap_form_xml("2.22")

    def test_child_cwd_and_paths_with_relative_work(self):
        work = self.session.root.parent
        original = Path.cwd()
        try:
            rest.os.chdir(work)
            session = rest.Native(self.session.profile, Path("."), 0, 3)
            self.addCleanup(session.close)
        finally:
            rest.os.chdir(original)
        session.executable = self.session.executable
        for _ in range(2):
            ok, errors = session.run_batch({"Good": self.xml})
            self.assertIn("Good", ok, errors)
        self.assertTrue(session.root.parent.samefile(work))

    def test_singleton_event_lists(self):
        plan = {k: dict(v, hosts=["ChartField", "Table"]) for k, v in rest.inventory().items()
                if v["xmlTag"] == "Events"}
        cases = rest.generate(plan, "2.22", {})
        rows = list(rest.paired(self.session, cases))
        platform = rest.assemble({}, rows, plan)
        self.assertEqual(len(platform["records"]), 6)
        for record in platform["records"]:
            for result in (record, rest.slim_record(record)):
                events = result["events"]
                self.assertEqual(set(events), set(rest.event_names(record["hostKind"])))
                self.assertFalse(result.get("observedDefaults"))
                self.assertNotIn("{0,1,0}", result.get("containerValues", {}).values())
                self.assertEqual(events["OnChange"]["listPath"], "[3]")
                if record["hostKind"] == "Table":
                    self.assertEqual(events["OnActivateRow"], {"status": "ignored", "needsContext": True})
                else:
                    self.assertEqual(events["Selection"]["listPath"], "[2][0]")
                for name, event in events.items():
                    if name == "OnActivateRow":
                        continue
                    self.assertEqual(event["status"], "stored")
                    self.assertIn(name, event["wire"])
                    self.assertIn('"EntryA"', event["wire"])
                    self.assertEqual(event["handlerSlot"], event["listPath"] + "[2]")
                    self.assertEqual(event["handlerWires"], ['"HandleA"', '"HandleB"'])
            if record["feature"] == "EventHandler.name":
                self.assertEqual(record["slotPaths"], ["[2][0][2]", "[3][2]"])

    def test_archived_mixed_events(self):
        cases = []
        for host, names in (("ChartField", ["OnActivate", "Selection"]), ("Table", ["OnChange", "OnActivateRow"])):
            def xml(handler):
                return "<Events>" + rest.event_xml(names[0], handler) + rest.event_xml(names[1], "Other") + "</Events>"
            args = "EventHandler.name", host, "2.22", "Events", "String"
            cases.append(rest.Case(args[0], host, "String", "Events", "HandleA", xml("HandleA"),
                                   rest.render(*args, xml("Old")), rest.render(*args, xml("HandleA"))))
        chart, table = rest.paired(self.session, cases)
        self.assertTrue(chart["exportReordered"])
        self.assertTrue(rest.slim_record(rest.summarize([chart]))["exportReordered"])
        self.assertNotIn("exportReordered", table)
        for row, path in ((chart, "[2][0][4]"), (table, "[3][2]")):
            self.assertNotIn("normalized", row)
            self.assertEqual(rest.summarize([row])["slotPaths"], [path])

    def test_event_continuation(self):
        work = self.session.root.parent / "work"
        plan = {k: dict(v, hosts=["ChartField"]) for k, v in rest.inventory().items()
                if v["xmlTag"] == "Events"}
        plan["FormAttribute.comment"] = rest.inventory()["FormAttribute.comment"]
        spec = self.session.profile.version + ":2.22"
        args = ["--work", str(work), "--min-free-gb", "0", "--ibcmd-root", str(work.parent)]
        info = dict(platform=self.session.profile.version, xmlVersion="2.22")
        meta = dict(platforms=[info], batchSize=5, enums={}, enumSources={}, literalSources={}, sources={})
        first = next(c for c in rest.generate(plan, "2.22", {}) if c.tag == "Events" and "<Event" not in c.control)
        previous = rest.replace(first, key="EventHandlerContainer.handlers", label="EntryA", kind="EventHandler")
        original = [previous, *rest.generate({"FormAttribute.comment": plan["FormAttribute.comment"]}, "2.22", {})]
        def session(*_):
            obj = rest.Native(self.session.profile, work.parent, 0, 5)
            obj.executable = self.session.executable
            return obj
        with patch.object(rest, "inventory", return_value=plan), patch.object(rest, "open_session", session), \
                patch.object(rest, "manifest", return_value=meta):
            with patch.object(rest, "generate", return_value=original):
                rest.main(["run", *args, "--platforms", spec])
            rest.main(["build", "--work", str(work)])
            with patch.object(rest, "replay", return_value=[]) as replay:
                rest.main(["verify", *args])
                self.assertIn(previous, [rest.replace(c, selected=False) for c in replay.call_args.args[1]])
            with patch.object(rest, "open_session", side_effect=AssertionError("offline only")):
                rest.main(["events", "--work", str(work), "--plan-only"])
            save = rest.save
            def interrupt(path, value):
                save(path, value)
                if path.parent.name == "events" and path.name == "0.json":
                    raise InterruptedError
            with patch.object(rest, "save", interrupt), self.assertRaises(InterruptedError):
                rest.main(["events", *args])
            with self.assertRaisesRegex(ValueError, "incomplete event"):
                rest.main(["build", "--work", str(work)])
            with patch.object(rest, "sources", return_value={"collector": "changed"}), \
                    self.assertRaisesRegex(ValueError, "event schedule changed"):
                rest.main(["events", *args])
            with patch.object(rest, "collect", wraps=rest.collect) as collect, \
                    patch.object(rest, "paired", wraps=rest.paired) as paired:
                rest.main(["events", *args])
                self.assertEqual(paired.call_count, 1)
                self.assertEqual(len(paired.call_args.args[1]), 2)
                new = collect.call_args.args[1]
                self.assertEqual(len(new), 2 * len(rest.event_names("ChartField")) - 1)
                self.assertTrue(all(c.tag == "Events" and c.variant != first.variant for c in new))
            with patch.object(rest, "open_session", side_effect=AssertionError("unexpected launch")), \
                    patch.object(rest, "sources", return_value={"reader": "changed"}):
                rest.main(["events", *args])
                rest.main(["build", "--work", str(work)])
            platform, = rest.read(next(work.glob("slim-*.json")))["platforms"]
            self.assertEqual(len(platform["records"]), 4)
            self.assertEqual(platform["probeCount"], len(new) + len(original))
            self.assertTrue(all(r["events"]["OnChange"]["listPath"] == "[3]"
                                for r in platform["records"] if "eventNamesTried" in r))
            self.assertNotIn("ambiguous", platform["stats"])
            for record in platform["records"]:
                self.assertNotIn("ambiguous", record["attemptCounts"])
                for event in record.get("events", {}).values():
                    self.assertEqual(event["handlerSlot"], event["listPath"] + "[2]")
            base = work / info["platform"] / "index.json"
            rest.save(base, dict(rest.read(base), changed=True))
            with self.assertRaisesRegex(ValueError, "event collection base changed"):
                rest.main(["build", "--work", str(work)])

    def test_process_pipeline(self):
        plan = rest.inventory()
        cases = rest.generate({"FormAttribute.comment": plan["FormAttribute.comment"]},
                              "2.22", rest.domains())
        rows = list(rest.paired(self.session, cases))
        self.assertEqual(rest.summarize(rows)["slotPaths"], ["[4][1]"])
        self.assertRegex(cases[0].label, r"^OracleProbeStr[a-f0-9]{8}$")
        self.assertEqual(rows[0]["diffs"][0]["probe"], '"' + cases[0].label + '"')
        self.assertEqual(self.session.calls, 6)
        self.assertEqual((self.session.root / "calls").read_text().split(),
                         ["create", "save", "export", "import", "save", "export"])

    def test_invalid_body_never_exported(self):
        self.session.invoke = Mock(return_value=rest.subprocess.CompletedProcess([], 0, "", ""))
        uid = str(rest.uuid.uuid5(rest.uuid.NAMESPACE_URL, "form-oracle/Bad"))
        for body in ("truncated}", "{partial", "{bad\ufffd}"):
            with self.subTest(body=body), tempfile.TemporaryDirectory(dir=self.session.root) as tmp, \
                    patch.object(rest.fo, "read_cf_members", return_value={uid + ".0": b""}), \
                    patch.object(rest.fo, "decode_cf_text_member", return_value=body):
                self.session.invoke.reset_mock()
                with self.assertRaisesRegex(rest.NativeError, "output: ValueError"):
                    self.session.attempt(Path(tmp), {"Bad": self.xml})
                self.assertEqual(self.session.invoke.call_count, 2)

    def test_process_refusal(self):
        ok, failed = self.session.run_batch({"Good": self.xml, "Bad": self.fault("reject")})
        self.assertEqual(list(ok), ["Good"])
        self.assertIn("line 17 unknown property Fault", failed["Bad"])
        self.assertNotIn(str(self.session.root), failed["Bad"])

    def fault(self, name):
        return rest.fo.wrap_form_xml("2.22", f"<Fault>{name}</Fault>")

    def test_recover(self):
        for failure in ("crash", "mystery", "save", "export", "corrupt", "hang"):
            with self.subTest(failure=failure):
                self.new_session()
                self.session.timeout = 1 if failure == "hang" else 3
                cases = [rest.Case("Form." + name, "Form", "String", "Fault", name,
                                   name, self.xml, self.fault(name)) for name in (failure, "other")]
                rest.calibrate(self.session, cases)
                bad, good = rest.paired(self.session, cases)
                self.assertEqual(bad["status"], "native_error")
                self.assertTrue(bad["message"])
                self.assertNotIn(str(self.session.root), bad["message"])
                self.assertEqual(good["status"], "no_storage_change")
                self.assertGreater((self.session.root / "calls").read_text().count("create"), 1)

    def test_noise(self):
        plan = rest.inventory()
        cases = rest.generate({"FormAttribute.comment": plan["FormAttribute.comment"]},
                              "2.22", rest.domains())
        info = rest.calibrate(self.session, cases)
        self.assertEqual(info["Attribute"]["paths"], ["[1][1]", "[1][2]"])
        self.assertEqual(self.session.calls, 6)
        self.assertEqual((self.session.root / "calls").read_text().count("create"), 2)
        rows = list(rest.paired(self.session, cases))
        self.assertEqual(rows[0]["diffs"][0]["path"], "[4][1]")
        a = dict(raw_body="{r,{name,guid,stable}}", exported_xml=self.xml)
        b = dict(raw_body="{r,{name2,guid2,stable}}", exported_xml=self.xml)
        case = rest.Case("Form.value", "Form", "int", "Value", "7", "", self.xml, self.xml)
        row = rest.measure(case, a, b, None, ["[1][0]", "[1][1]"])
        self.assertEqual(row["status"], "no_storage_change")
        self.assertEqual(len(row["noise"]), 2)


    def test_partial_export(self):
        self.session.evidence = self.session.root / "pilot"
        self.session.evidence.mkdir()
        _, failed = self.session.run_batch({"Bad": self.fault("export")})
        self.assertEqual(failed["Bad"].stage, "export")
        case = rest.Case("Button.parameter", "Button", "Value", "Parameter", "17", "", "", "")
        row = rest.measure(case, None, None, failed["Bad"])
        self.assertEqual((row["status"], row["stage"]), ("native_error", "export"))
        outputs = [rest.read(f) for f in self.session.evidence.glob("output-*.json")]
        self.assertTrue(any("Bad" in output and output["Bad"]["raw_body"] for output in outputs))

    def test_archive_resume(self):
        directory = self.session.root / "evidence"
        directory.mkdir()
        for i in range(2):
            if i:
                self.new_session()
            self.session.meter(directory / "calls.json")
            self.session.archive = rest.Archive(directory)
            self.session.run_batch({"Bad": self.fault("reject")})
            self.session.run_batch({"Broken": self.fault("export")})
        store = rest.Archive(directory)
        calls = sorted(directory.glob("call-*.json"))
        self.assertEqual(len(calls), rest.read(directory / "calls.json"))
        self.assertIn("Form.xml", store.load(rest.read(calls[0]))["stderr"])
        attempts = [rest.read(f) for f in directory.glob("attempt-*.json")]
        self.assertEqual(sum("Bad" in a["inputs"] for a in attempts), 2)
        bodies = [a["outputs"]["Broken"]["raw_body"] for a in attempts if "Broken" in a["outputs"]]
        self.assertEqual(len(bodies), 2)
        self.assertTrue(all(store.text(d).startswith("{") for d in bodies))

    def test_unfiltered_native_trace(self):
        self.session.evidence = self.session.root / "pilot"
        self.session.evidence.mkdir()
        _, failed = self.session.run_batch({"Bad": self.fault("reject")})
        call = rest.read(self.session.evidence / "call-00001.json")
        self.assertIn(str(self.session.root), call["stderr"])
        self.assertNotIn(str(self.session.root), failed["Bad"])


class ProvenanceTests(unittest.TestCase):
    def test_domains(self):
        import zipfile
        enums = rest.domains()
        self.assertEqual(enums.sources["AutofillHint"], "matrix, possibly cut at 12")
        self.assertEqual(enums.sources["ButtonRepresentation"], "candidate")
        self.assertEqual(enums.sources["CurrentRowUse"], "matrix")
        with tempfile.TemporaryDirectory() as tmp:
            plugins = Path(tmp) / "1c-edt-2026.1.2+7" / "plugins"
            plugins.mkdir(parents=True)
            jar = plugins / "com._1c.g5.v8.dt.form.model_1.2.3.jar"
            with zipfile.ZipFile(jar, "w") as archive:
                archive.writestr("model/Form.xcore", 'enum AutofillHint {\n^One as "First" = 1,\n'
                                 + ",\n".join("Value" + str(i) for i in range(16)) + "\n}")
            enums = rest.domains(plugins)
            self.assertEqual(enums.sources["AutofillHint"], "Form.xcore 2026.1.2+7")
            self.assertEqual(len(enums["AutofillHint"]), 17)
            self.assertEqual(enums["AutofillHint"][0], "First")

    def test_reference_comparison(self):
        c = rest.Case("Button.commandName", "Button", "Command", "CommandName", "link", "", "", "")
        expected = dict(status="rejected_by_platform", error="unknown property in form A")
        actual = dict(status="refused", message="unknown property in form B", reasonClass="unknown property")
        self.assertIsNone(rest.reference_difference(c, expected, actual))
        actual.update(reasonClass="bad value")
        self.assertEqual(rest.reference_difference(c, expected, actual)["kind"], "reasonClass")
        actual.update(status="control_refused")
        self.assertEqual(rest.reference_difference(c, expected, actual)["kind"], "status")
        expected = dict(status="measured", xmlExport="present", xmlValue="Form.Command.Run",
                        diffs=[dict(path="[x]", control="0", probe="43")])
        actual = dict(status="measured", xmlExport="present", xmlValues=["Form.Command.Run"],
                      diffs=[dict(path="[x]", control="0", probe=str(rest.uuid.uuid4()))])
        difference = rest.reference_difference(c, expected, actual)
        self.assertEqual(difference["kind"], "reference_representation")
        self.assertNotEqual(difference["expected"], difference["observed"])

    def test_replay_ignores_only_noise(self):
        a = dict(status="measured", diffs=[dict(path="[x]", control="0", probe="43")],
                 bodySha256="a", noise=[dict(path="[y]", probe="one")])
        b = dict(a, bodySha256="b", noise=[dict(path="[y]", probe="two")])
        self.assertEqual(rest.comparable(a, ["[y]"]), rest.comparable(b, ["[y]"]))
        b["diffs"] = []
        self.assertNotEqual(rest.comparable(a, ["[y]"]), rest.comparable(b, ["[y]"]))


class PilotTests(unittest.TestCase):
    def setUp(self):
        import io
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name) / "work"
        build = "8.5.4." + "9999"
        self.spec = build + ":2.22"
        self.args = ["--work", str(self.work), "--min-free-gb", "0", "--ibcmd-root", temp.name,
                     "--platforms", self.spec]
        profile = rest.profile(self.spec, Path(temp.name))
        exe = Path(profile.ibcmd_path)
        exe.parent.mkdir(parents=True)
        exe.write_bytes(b"fake")
        self.session = rest.Native(profile, Path(temp.name), 0, 10)
        self.session.executable = [sys.executable, Path(__file__).with_name("fake_form_ibcmd.py").resolve()]
        self.addCleanup(self.session.close)
        self.out = io.StringIO()
        for mock in (patch.object(rest, "open_session", return_value=self.session),
                     patch.object(sys, "stdout", self.out)):
            mock.start()
            self.addCleanup(mock.stop)

    def test_pilot(self):
        self.assertEqual(rest.main(["pilot", *self.args]), 0)
        self.assertLessEqual(self.session.calls, 40)
        self.assertGreaterEqual(self.session.calls, 12)
        cases = rest.generate(rest.inventory(), "2.22", rest.domains())
        self.assertEqual(set(self.session.noise), {c.host for c in cases})
        families = {(c.key.split(".")[0], c.kind) for c in cases}
        lines = self.out.getvalue().splitlines()
        self.assertIn("family\ttype\thost\tstatus\treason\tmessage\tseconds/call", lines)
        rows = [line.split("\t") for line in lines if line.count("\t") == 6]
        self.assertEqual(Counter(tuple(r[:2]) for r in rows if r[0] not in ("family", "control")),
                         Counter(families))
        self.assertTrue(all(float(r[-1]) >= 0 for r in rows if r[0] != "family"))
        self.assertFalse((self.work / "manifest.json").exists())

    def test_broken_platform_stops_pilot(self):
        result = rest.subprocess.CompletedProcess([], 17, "", "")
        with patch.object(rest.Native, "launch", return_value=result) as calls:
            with self.assertRaisesRegex(RuntimeError, "environment"):
                rest.main(["pilot", *self.args])
            self.assertEqual(calls.call_count, 6)

    def test_custom_budget(self):
        self.assertEqual(rest.main(["pilot", *self.args, "--max-calls", "2"]), 1)
        self.assertEqual(self.session.calls, 2)
        self.assertIn("budget", self.out.getvalue())

    def test_local_pilot_evidence(self):
        plan = rest.inventory()
        small = {"FormAttribute.comment": plan["FormAttribute.comment"]}
        with patch.object(rest, "inventory", return_value=small):
            self.assertEqual(rest.main(["pilot", *self.args]), 0)
        self.assertEqual(self.session.limit, 150)
        evidence, = self.work.glob("pilot-*")
        saved = rest.read(evidence / "report.json")
        self.assertEqual(len(saved["rows"]), 2)
        calls = sorted(evidence.glob("call-*.json"))
        self.assertEqual(len(calls), self.session.calls)
        self.assertTrue(all("stdout" in rest.read(c) and "stderr" in rest.read(c) for c in calls))
        outputs = [rest.read(c) for c in sorted(evidence.glob("output-*.json"))]
        for case in rest.generate(small, "2.22", rest.domains()):
            control, probe = [out[case.name] for out in outputs if case.name in out]
            self.assertEqual(control["exported_xml"], case.control)
            self.assertEqual(probe["exported_xml"], case.variant)
            self.assertIn(case.label, probe["raw_body"])
            self.assertNotEqual(control["raw_body"], probe["raw_body"])

    def test_default_timeout(self):
        with patch.object(rest, "pilot", return_value=0) as pilot:
            rest.main(["pilot", *self.args])
            self.assertEqual(pilot.call_args.args[0].timeout, 60)

    def test_budget_includes_failures(self):
        result = rest.subprocess.CompletedProcess([], 17, "", "unknown property")
        with patch.object(rest.Native, "launch", return_value=result) as calls:
            self.assertNotEqual(rest.main(["pilot", *self.args, "--max-calls", "40"]), 0)
            self.assertEqual(calls.call_count, 40)
            self.assertIn("budget", self.out.getvalue())
            self.assertIn("not_probed", self.out.getvalue())

    def test_only_one_build(self):
        with patch.object(sys, "stderr", self.out), self.assertRaises(SystemExit):
            rest.main(["pilot", *self.args, self.spec])
        self.assertIn("one build", self.out.getvalue())
        self.assertFalse(self.work.exists())

    def test_screen_before_batch_of_75(self):
        key = "AdditionContainer.searchControlAddition"
        plan = {key: dict(rest.inventory()[key], hosts=["Form"])}
        nested = rest.generate(plan, "2.22", rest.domains())
        cases = [rest.replace(c, variant=c.variant.replace("</Form>", "<Fault>hang</Fault></Form>"))
                 for c in nested]
        cases.extend(rest.Case(f"Form.safe{i}", "Form", "String", "Fault", "ok", "<Fault>ok</Fault>",
                               rest.fo.wrap_form_xml("2.22"), rest.fo.wrap_form_xml("2.22", "<Fault>ok</Fault>"))
                     for i in range(75 - len(cases)))
        self.session.timeout = 1
        with patch.object(rest, "generate", return_value=cases), patch.object(rest, "inventory", return_value=plan):
            rest.main(["run", *self.args])
        directory = self.work / self.spec.split(":")[0]
        archive = rest.Archive(directory)
        traces = [archive.load(rest.read(f)) for f in directory.glob("call-*.json")]
        count = sum(t["exit"] == "timeout" for t in traces)
        self.assertLessEqual(count, 2)
        self.assertEqual(count, 1)
        attempts = [rest.read(f)["inputs"] for f in sorted(directory.glob("attempt-*.json"))]
        probes = [a for a in attempts if any(n.startswith("Probe") for n in a)]
        self.assertEqual(probes[:2], [{cases[0].name: rest.fo.sha256_text(xml)}
                                      for xml in (cases[0].control, cases[0].variant)])
        rows, _, _ = rest.reconstruct(directory)
        self.assertEqual(len(rows), 75)
        self.assertEqual(sum(r.get("stage") == "timeout" for r in rows), 1)
        self.assertEqual(sum(r.get("reason") == "hang guard" for r in rows), 1)
        self.assertEqual(sum(r["status"] == "no_storage_change" for r in rows), 73)
        self.assertIn("screen 1/1", self.out.getvalue())
        self.assertIn("1 skipped", self.out.getvalue())
        self.assertIn("1 timeouts", self.out.getvalue())

    def test_foreign_timeout_is_only_a_hint(self):
        key = "FormAttribute.comment"
        plan = {key: rest.inventory()[key]}
        directory = self.work.parent / "prior" / "other-build"
        directory.mkdir(parents=True)
        source = directory / "isolation.json"
        rest.save(source, dict(timeouts=[[key, "Attribute", "Attribute"]], exports=[key]))
        results, counts = [], []
        for i, hint in enumerate((None, source, directory.parent)):
            work = self.work.parent / f"run{i}"
            session = rest.Native(self.session.profile, work.parent, 0, 5)
            self.addCleanup(session.close)
            session.executable = self.session.executable
            args = ["run", "--work", str(work), *self.args[2:]]
            if hint:
                args.extend(["--isolation-from", str(hint)])
            with patch.object(rest, "open_session", return_value=session), \
                    patch.object(rest, "inventory", return_value=plan):
                rest.main(args)
            root = work / self.spec.split(":")[0]
            counts.append(rest.read(root / "calls.json"))
            rows, _, _ = rest.reconstruct(root)
            results.append(rest.comparable(rows, True))
            self.assertTrue(all(r["status"] == "measured" for r in rows))
            if hint:
                meta = rest.read(work / "manifest.json")
                self.assertEqual(meta["isolationHints"]["pairs"], [[key, "Attribute"]])
                self.assertNotIn(str(directory), str(meta))
                self.assertFalse(session.hangs)
                self.assertFalse(session.export_failures)
        self.assertEqual(results[0], results[1])
        self.assertEqual(results[0], results[2])
        self.assertGreater(counts[1], counts[0])
        self.assertEqual(counts[1], counts[2])
        # A source build can discover more timeouts while this run is paused.
        rest.save(source, dict(timeouts=[], exports=[]))
        resumed = rest.Native(self.session.profile, work.parent, 0, 5)
        self.addCleanup(resumed.close)
        resumed.attempt = Mock(side_effect=AssertionError)
        with patch.object(rest, "open_session", return_value=resumed), \
                patch.object(rest, "inventory", return_value=plan):
            rest.main(args)
        self.assertEqual(meta, rest.read(work / "manifest.json"))

    def test_progress(self):
        plan = rest.inventory()
        with patch.object(rest, "inventory", return_value={"FormAttribute.comment": plan["FormAttribute.comment"]}):
            self.assertEqual(rest.main(["run", *self.args, "--batch-size", "1"]), 0)
        self.assertIn("1/2", self.out.getvalue())
        self.assertIn("ETA", self.out.getvalue())
        self.assertIn("s/call", self.out.getvalue())


class EnvelopeTests(unittest.TestCase):
    def test_long_outside(self):
        a = "{r,{bag},{" + ",".join(["a"] * 40) + "}}"
        b = "{r,{bag},{" + ",".join(["b"] * 40) + "}}"
        row = BodyTests().row(a, b)
        self.assertEqual([d["path"] for d in row["outsideRecord"]],
                         [f"[2][{i}]" for i in range(40)])

    def test_missing_export_target_keeps_evidence(self):
        xml = rest.render("Fake.value", "Button", "2.22", "Value", "String", "")
        case = rest.Case("Fake.value", "Button", "String", "Value", "x", "", xml, xml)
        a = dict(raw_body='{r,{{41,"ProbeTarget",a}},before}', exported_xml=xml)
        b = dict(raw_body='{r,{{41,"ProbeTarget",b}},after}', exported_xml="<Form/>")
        row = rest.measure(case, a, b, None)
        self.assertEqual(row["status"], "ambiguous")
        self.assertEqual(row["outsideRecord"], [dict(path="[2]", control="before", probe="after")])
        self.assertEqual(row["diffs"], [dict(path="[2]", control="a", probe="b")])

    def test_no_mixed_shape_slots(self):
        common = dict(feature="Fake.mode", hostKind="Button", modelType="Mode", status="measured",
                      shapeEvidence="candidate", xmlExport="present")
        a = dict(common, xmlTag="Mode", label="enum_First", diffs=[dict(path="[a]", control="0", probe="a")])
        b = dict(common, xmlTag="@Mode", label="enum_Second", diffs=[dict(path="[b]", control="0", probe="b")])
        self.assertEqual(rest.summarize([a, b])["status"], "ambiguous")

    def test_candidate_control_matches_shape(self):
        plan = rest.inventory()
        key = "FormTypeLink.datapath"
        c = rest.generate({key: plan[key]}, "2.22", rest.domains())[0]
        alternate, = c.alternatives
        self.assertIn("<LinkByType>", alternate.control)
        self.assertNotIn("<TypeLink>", alternate.control)
        session = Mock()
        def batch(forms):
            failed = {n: "unknown property TypeLink" for n, xml in forms.items() if "<TypeLink>" in xml}
            return {n: dict(exported_xml=xml, raw_body='{r,{{41,"ProbeTarget",a}}}')
                    for n, xml in forms.items() if n not in failed}, failed
        session.run_batch.side_effect = batch
        row, = rest.paired(session, [c])
        self.assertEqual(row["status"], "no_storage_change")
        self.assertEqual(row["attempts"][0]["status"], "control_refused")
        self.assertEqual(row["controlSha256"], rest.fo.sha256_text(alternate.control))

    def test_partial_pilot(self):
        with tempfile.TemporaryDirectory() as tmp:
            session = rest.Native(None, Path(tmp), 0, 1)
            self.addCleanup(session.close)
            session.attempt = Mock(side_effect=[({}, "CommonForms/Bad/Ext/Form.xml unknown property"),
                                                rest.CallLimit("budget")])
            _, failures = session.run_batch({"Bad": "", "Pending": ""})
            self.assertIn("unknown property", failures["Bad"])
            self.assertIsInstance(failures["Pending"], rest.CallLimit)

    def test_alternative_preserves_value(self):
        plan = rest.inventory()
        cases = rest.generate({k: v for k, v in plan.items() if v["modelType"] in
                               ("Color", "Picture", "Font", "Table")}, "2.22", rest.domains())
        for c in cases:
            for alt in c.alternatives:
                self.assertNotIn(f">{c.label}</Value>", alt.fragment)
                self.assertNotEqual(c.fragment, alt.fragment)
                rest.target(rest.ET.fromstring(alt.variant), alt.host)


class EvidenceTests(unittest.TestCase):
    @staticmethod
    def mode(label, before, after, export="present"):
        row = BodyTests().row(before, after, label=label)
        return dict(row, modelType="Mode", label="enum_" + label, xmlExport=export)

    def test_repetitions_and_auto(self):
        def probe(key, tag, literal, exported):
            xml = f"<{tag}>{literal}</{tag}>"
            case = rest.Case(key, "Form", "Mode", tag, "enum_" + literal, xml,
                             "<Form/>", "<Form>" + xml + "</Form>")
            return rest.measure(case, dict(raw_body="{r,{1,1}}", exported_xml=case.control),
                                dict(raw_body="{r,{2,3}}", exported_xml="<Form>" + exported + "</Form>"), None)
        row = probe("Form.mode", "Mode", "MakeDisable", "<Mode>MakeDisable</Mode>" * 3)
        self.assertEqual(row["repetitionCount"], 3)
        self.assertEqual(row["xmlValues"], ["MakeDisable"])
        self.assertEqual(rest.summarize([row])["enumMap"]["MakeDisable"]["[0]"], "2")
        auto = probe("FormField.editMode", "EditMode", "Auto",
                     "<EditMode>EnterOnInput</EditMode><AutoEditMode>true</AutoEditMode>")
        self.assertEqual(rest.summarize([auto])["enumMap"]["Auto"], {"[0]": "2", "[1]": "3"})
        rewrite = probe("FormField.editMode", "EditMode", "Auto", "<EditMode>EnterOnInput</EditMode>")
        self.assertIn("normalized", rewrite)
        base = self.mode("B", "{r,{0}}", "{r,{0}}")
        self.assertEqual(rest.summarize([base, rewrite])["status"], "normalized")

    def test_coordinates_and_roles(self):
        region = self.mode("A", "{r,{0,x}}", "{r,{1,{a},x}}")
        later = dict(self.mode("B", "{r,{0,x}}", "{r,{0,y}}"), feature="Form.other", xmlTag="Other")
        result = rest.assemble({}, [region, later])
        self.assertEqual(result["insertionPoints"]["Form"][0]["countMember"], 0)
        uncertain = self.mode("A", "{r,{4,x}}", "{r,{9,{a},x}}")
        point, = rest.assemble({}, [uncertain])["insertionPoints"]["Form"]
        self.assertNotIn("countMember", point)
        self.assertTrue(next(r for r in result["records"] if r["feature"] == "Form.other")["afterInsertion"])
        child = dict(self.mode("C", "{r,{1,2}}", '{r,{81,"NestedA"}}'), modelType="ContextMenu",
                     xml='<ContextMenu id="81" name="NestedA"/>')
        summary = rest.summarize([child])
        self.assertEqual(summary["slotPaths"], [])
        self.assertEqual(summary["status"], "child_identity")
        self.assertEqual(set(summary["slotRoles"].values()), {"child_identity"})
        single = dict(child, modelType="Addition", diffs=child["diffs"][1:])
        self.assertEqual(rest.summarize([single])["slotPaths"], [])
        self.assertEqual(rest.summarize([single])["status"], "child_identity")
        self.assertEqual(rest.summarize([single])["slotRoles"], {"[1]": "child_identity"})
        event = dict(later, feature="EventHandler.event")
        dropped = dict(event, label="Selection", diffs=[], status="no_storage_change", xmlExport="omitted")
        self.assertEqual(rest.summarize([event, dropped])["observedDefaults"], [])

    def test_all_coordinates_after_insertion(self):
        insert = self.mode("A", "{r,{0,x}}", "{r,{1,y,x}}")
        rows = [insert]
        for key, before, after in (
                ("region", "{r,{0,{0},{0}}}", "{r,{0,{1,a},{1,b}}}"),
                ("scalar", "{r,{0,x}}", "{r,{0,y}}"),
                ("root", "{r,{0,x}}", "{r,{0,x,y}}"),
                ("rewrite", "{r,{0,{a,{0}}}}", "{r,{0,{b,{1,z}}}}")):
            row = dict(self.mode("B", before, after), feature="Form." + key)
            if key == "rewrite":
                row["normalized"] = {"B": "C"}
            rows.append(row)
        platform = rest.assemble({}, rows)
        for rec in platform["records"]:
            edits = [d for row in rec["probes"].values() for d in row["diffs"]]
            indexes = [int(d["path"].split("]")[0][1:]) if d["path"] else d["start"] for d in edits]
            expected = any(i >= point["start"] + point["controlLength"] for i in indexes
                           for point in platform["insertionPoints"]["Form"] if point["feature"] != rec["feature"])
            self.assertEqual(bool(rec.get("afterInsertion")), expected, rec["feature"])

    def test_event_coordinates_after_insertion(self):
        insert = self.mode("A", "{r,{0,x}}", "{r,{1,y,x}}")
        for field in ("listPath", "handlerSlot"):
            event = dict(hostKind="Form", feature=rest.EVENT_NAME, events={"OnOpen": {field: "[1][2]"}})
            rest.insertion_points([rest.summarize([insert]), event])
            self.assertTrue(event["afterInsertion"], field)

    def test_slim_normalized_coordinates(self):
        row = dict(self.mode("A", "{r,{{a,{0}}}}", "{r,{{b,{1,z}}}}"), normalized={"A": "C"})
        result = rest.slim_record(rest.summarize([row]))
        self.assertEqual(result["status"], "normalized")
        self.assertEqual(result["wireValuesByPath"], {})
        edits = result["regions"][row["label"]]
        self.assertEqual([d["path"] for d in edits], ["[0][0]", "[0][1]"])
        self.assertTrue(all(d["base"] == "record" for d in edits))

    def test_slim_mixed_rewrite_keeps_edits(self):
        def probe(label, before, after, exported):
            xml = f"<Value>{label}</Value>"
            case = rest.Case("Fake.value", "Form", "String", "Value", label, xml,
                             "<Form/>", "<Form>" + xml + "</Form>")
            control = dict(raw_body=before, exported_xml=case.control)
            variant = dict(raw_body=after, exported_xml="<Form>" + exported + "</Form>")
            return rest.measure(case, control, variant, None)

        accepted = probe("A", "{r,{1,1}}", "{r,{2,3}}", "<Value>A</Value>")
        rewritten = probe("B", "{r,{1,1}}", "{r,{4,5}}", "<Value>C</Value>")
        self.assertIn("normalized", rewritten)
        result = rest.slim_record(rest.summarize([accepted, rewritten]))
        self.assertEqual(result["status"], "multi_slot")
        self.assertNotIn("probes", result)
        self.assertEqual(sorted(result["wireValuesByPath"]), sorted(e["path"] for e in accepted["diffs"]))
        # The rewritten probe is not accepted, so its edits are not in the wire
        # maps; they survive as regions instead of disappearing with the probes.
        self.assertEqual(set(result["regions"]), {rewritten["label"]})
        edits = result["regions"][rewritten["label"]]
        self.assertEqual([edit["path"] for edit in edits], [e["path"] for e in rewritten["diffs"]])
        self.assertTrue(all(edit["base"] == "record" for edit in edits))
        region = self.mode("A", "{r,{0,x}}", "{r,{1,{a},x}}")
        unchanged = rest.slim_record(rest.summarize([region]))
        self.assertEqual(unchanged["status"], "region")
        self.assertEqual(set(unchanged["regions"]), {region["label"]})
        self.assertTrue(all(edit["base"] == "record" for edit in unchanged["regions"][region["label"]]))

    def test_omission_needs_a_successful_probe(self):
        missing = self.mode("A", "{r,{0}}", "{r,{0}}", "omitted")
        body = '{rev,{bag,{41,"ProbeTarget",a}},module,{tail}}'
        ambiguous = BodyTests().row(body, body.replace("tail", "other").replace(",a}", ",b}"))
        self.assertEqual(ambiguous["status"], "ambiguous")
        self.assertTrue(ambiguous["diffs"])
        old = rest.assemble({}, [missing])
        rest.classify_omissions([old, rest.assemble({}, [ambiguous])])
        self.assertEqual(old["records"][0]["status"], "shape_unproven")
        accepted = self.mode("A", "{r,{0}}", "{r,{1}}")
        xml = "<Value>B</Value>"
        case = rest.Case("Fake.value", "Form", "String", "Value", "B", xml,
                         "<Form/>", "<Form>" + xml + "</Form>")
        item = dict(raw_body="{r,{1}}", exported_xml=case.control)
        refused = rest.measure(case, item, item, "unknown element")
        self.assertEqual(refused["status"], "refused")
        old = rest.assemble({}, [missing])
        rest.classify_omissions([old, rest.assemble({}, [accepted, refused])])
        self.assertEqual(old["records"][0]["status"], "absent_in_build")

    def test_host_proof_across_builds(self):
        missing = self.mode("A", "{r,{0}}", "{r,{0}}", "omitted")
        stored = self.mode("A", "{r,{0}}", "{r,{1}}")
        event = dict(feature="EventHandler.name", xmlTag="Events", eventNames=["Click"], hostKind="UsualGroup")
        old = rest.assemble({}, [dict(missing, hostKind="Button"), dict(missing, **event)])
        new = rest.assemble({}, [stored, dict(stored, exportedEvents=["Click"], **event)])
        rest.classify_omissions([old, new])
        self.assertEqual({r["hostKind"]: r["status"] for r in old["records"]},
                         {"Button": "not_applicable_to_host", "UsualGroup": "absent_in_build"})
        local = rest.assemble({}, [missing])
        local["records"].extend(rest.assemble({}, [stored])["records"])
        rest.classify_omissions([local])
        self.assertEqual(local["records"][0]["status"], "shape_unproven")

    def test_shape_proof_includes_tried_element_before_attribute(self):
        missing = dict(self.mode("A", "{r,{0}}", "{r,{0}}", "omitted"), xmlTag="@Value",
                       attempts=[dict(xmlTag="Value"), dict(xmlTag="@Value")])
        old = rest.assemble({}, [missing, dict(missing, hostKind="Button")])
        new = rest.assemble({}, [self.mode("A", "{r,{0}}", "{r,{1}}")])
        rest.classify_omissions([old, new])
        self.assertEqual({r["hostKind"]: r["status"] for r in old["records"]},
                         {"Button": "not_applicable_to_host", "Form": "absent_in_build"})

    def test_archived_removal_and_changed_handler(self):
        event = rest.event_xml("OnOpen", "Alpha")
        xml = "<Form><Events>" + event + "</Events></Form>"
        old = dict(raw_body='{r,{{1,id,"Alpha",1,0}}}', exported_xml=xml)
        empty = dict(raw_body="{r,{{0,1,0}}}", exported_xml="<Form/>")
        case = rest.Case("EventHandler.event", "Form", "Event", "Events", "empty", "<Events/>",
                         xml, "<Form><Events/></Form>")
        row = rest.measure(case, old, empty, None)
        record, = rest.assemble({}, [row])["records"]
        self.assertNotIn("{0,1,0}", record["containerValues"].values())
        self.assertIn("Alpha", record["events"]["OnOpen"]["wire"])
        changed = rest.replace(case, key="EventHandler.name", variant=xml.replace("Alpha", "Beta"))
        self.assertIn("normalized", rest.measure(changed, old, old, None))

    def test_asymmetric_sibling_drop_is_a_rewrite(self):
        def xml(handler, sibling):
            return ("<Form><Events>" + rest.event_xml("OnOpen", handler) +
                    (rest.event_xml("OnClose", "Other") if sibling else "") + "</Events></Form>")
        case = rest.Case(rest.EVENT_HANDLER, "Form", "String", "Events", "OnOpen", "",
                         xml("Old", True), xml("New", True))
        before = dict(raw_body='{r,{{1,id,"Old",1,0}}}', exported_xml=case.control)
        after = dict(raw_body='{r,{{1,id,"New",1,0}}}', exported_xml=xml("New", False))
        row = rest.measure(case, before, after, None)
        self.assertIn("normalized", row)
        self.assertFalse(rest.summarize([row]).get("slotPaths"))

    def test_event_failures_and_handler_list(self):
        plan = {k: dict(v, hosts=["Form"]) for k, v in rest.inventory().items() if v["xmlTag"] == "Events"}
        cases = {(c.key, c.label): c for c in rest.generate(plan, "2.22", {})}
        def pair(key, name, before, after, error=None):
            c = cases[key, name]
            return rest.measure(c, before and dict(raw_body=before, exported_xml=c.control),
                                after and dict(raw_body=after, exported_xml=c.variant), error)

        presence = pair(rest.EVENT_NAME, "OnOpen", "{r,{{0,1,0}}}", '{r,{{1,id,"EntryA",1,0}}}')
        handler = pair(rest.EVENT_HANDLER, "OnOpen", '{r,{{1,id,"HandleA",1,0}}}',
                       '{r,{{1,id,"HandleB",1,0}}}')
        moved = dict(handler, diffs=[dict(handler["diffs"][0], path="[1][2]")])
        self.assertNotIn("handlerSlot", rest.event_evidence([presence, moved])["OnOpen"])
        rows = [presence, handler,
                pair(rest.EVENT_HANDLER, "OnClose", None, None, "unknown element"),
                pair(rest.EVENT_NAME, "OnClose", "{r,{0}}", None, "unknown element"),
                pair(rest.EVENT_NAME, "OnCreateAtServer", None, None, rest.NativeError("timeout", "stalled"))]
        for rec in rest.assemble({}, rows, plan)["records"]:
            for result in (rec, rest.slim_record(rec)):
                events = result["events"]
                self.assertEqual(events["OnClose"]["status"], "refused")
                self.assertEqual(events["OnOpen"]["handlerSlot"], "[0][2]")
                if result["feature"] == rest.EVENT_HANDLER:
                    self.assertEqual(result["status"], "measured")
                    self.assertEqual(result["slotPaths"], ["[0][2]"])
                    self.assertEqual(result["incomplete"], ["OnClose"])
                else:
                    self.assertEqual(events["OnCreateAtServer"]["status"], "native_error")

    def test_ignored_event_context(self):
        cases = (("Form", "BeforeWrite"), ("Form", "AfterWrite"), ("Table", "OnActivateRow"), ("InputField", "Click"))
        rows = [dict(hostKind=host, feature=rest.EVENT_NAME, status="no_storage_change",
                     eventNames=[n], eventBindings=[[], [[n, "EntryA"]]], containers=["{{0,1,0}}"])
                for host, n in cases]
        events = rest.event_evidence(rows)
        for _, n in cases[:3]:
            self.assertEqual(events[n], {"status": "ignored", "needsContext": True})
        self.assertEqual(events["Click"], {"status": "ignored"})

    def test_scalar_slot_invariant(self):
        row = dict(self.mode("A", "{r,{1,2}}", '{r,{81,"NestedA"}}'), modelType="ContextMenu",
                   xml='<ContextMenu id="81" name="NestedA"/>')
        for kind in ("ContextMenu", "Mode"):
            for diffs in (row["diffs"], row["diffs"][:1]):
                result = rest.summarize([dict(row, modelType=kind, diffs=diffs)])
                self.assertEqual(result["status"] in ("measured", "multi_slot"), bool(result["slotPaths"]))

    def test_event_name_must_be_proven_on_this_host(self):
        stored = dict(self.mode("A", "{r,{0}}", "{r,{1}}"), feature="EventHandler.name",
                      xmlTag="Events", eventNames=["OnOpen"])
        omitted = dict(self.mode("A", "{r,{0}}", "{r,{0}}", "omitted"), feature="EventHandler.name",
                       xmlTag="Events", hostKind="Pages", eventNames=["OnChange"])
        platform = rest.assemble({}, [stored, omitted])
        rest.classify_omissions([platform])
        record = next(r for r in platform["records"] if r["hostKind"] == "Pages")
        self.assertEqual(record["status"], "shape_unproven")
        self.assertIn("OnChange", record["reason"])

    def test_slim_region_evidence(self):
        for before, after, base in (("{r,{0,x}}", "{r,{1,y,x}}", "record"),
                                    ("{r,{x},{0}}", "{r,{x},{1,y}}", "envelope")):
            row = self.mode("A", before, after)
            record = rest.slim_record(rest.summarize([row]))
            self.assertEqual(record["status"], "region")
            edit, = record["regions"][row["label"]]
            self.assertEqual(edit["base"], base)
            for key in ("path", "start", "controlLength", "probeLength", "control", "probe"):
                self.assertEqual(edit[key], (row["diffs"] or row["outsideRecord"])[0][key])
            self.assertNotIn("probes", record)

    def test_nested_shift_scope(self):
        growth = self.mode("A", "{r,{{0},x}}", "{r,{{1,y},x}}")
        inner = dict(self.mode("B", "{r,{{1,y},x}}", "{r,{{1,z},x}}"), feature="Form.inner")
        sibling = dict(self.mode("C", "{r,{{0},x}}", "{r,{{0},z}}"), feature="Form.sibling")
        result = rest.assemble({}, [growth, inner, sibling])
        self.assertIn("root level only", result["pathBase"])
        self.assertEqual(result["insertionPoints"]["Form"], [])
        rows = {r["feature"]: r for r in result["records"]}
        self.assertTrue(rows["Form.inner"]["nestedShift"])
        self.assertFalse(rows[growth["feature"]].get("nestedShift"))
        self.assertFalse(rows["Form.sibling"].get("nestedShift"))
        root = rest.assemble({}, [self.mode("D", "{r,{0,x}}", "{r,{1,y,x}}")])
        self.assertEqual(root["insertionPoints"]["Form"][0]["scope"], "root level only")

    def test_compact_attempt_counts(self):
        row = self.mode("A", "{r,{0}}", "{r,{0}}", "omitted")
        row["attempts"] = [dict(xmlTag="A", status="refused", reasonClass="bad value"),
                           dict(xmlTag="B", status="no_storage_change", xmlExport="omitted")]
        record = rest.slim_record(rest.summarize([row]))
        self.assertEqual(record["attemptCounts"], {"refused": 1, "ignored": 1})
        self.assertEqual(record["refusalClasses"], {"bad value": 1})
        self.assertNotIn("attempts", record)

    def test_omission_classes(self):
        row = self.mode("A", "{r,{0}}", "{r,{0}}", "omitted")
        stored = self.mode("A", "{r,{0}}", "{r,{1}}")
        a = rest.assemble({}, [row])
        b = rest.assemble({}, [stored, dict(row, hostKind="Button")])
        wrong_tag = rest.assemble({}, [dict(stored, xmlTag="Different"), dict(row, hostKind="Button")])
        rest.classify_omissions([a, wrong_tag])
        self.assertEqual(a["records"][0]["status"], "shape_unproven")
        rest.classify_omissions([a])
        self.assertEqual(a["records"][0]["status"], "shape_unproven")
        rest.classify_omissions([a, b])
        self.assertEqual(a["records"][0]["status"], "absent_in_build")
        self.assertEqual(b["records"][0]["status"], "not_applicable_to_host")

    def test_export_facets_and_rewrites(self):
        def compare(source, export):
            tag = source.split(">")[0].split()[0][1:]
            root = ('<Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" '
                    'xmlns:a="urn:data" xmlns:b="urn:data">')
            c = rest.Case("Fake.tag", "Form", "Value", tag, "value", source, "<Form/>",
                          root + source + "</Form>")
            return rest.measure(c, dict(raw_body="{r,{z}}", exported_xml=c.control),
                                dict(raw_body="{r,{x}}", exported_xml=root + export + "</Form>"), None)
        source = '<Value xsi:type="a:Color">x</Value>'
        for other in ("b:Color", "b:Other", None):
            export = source.replace("a:Color", other) if other else "<Value>x</Value>"
            row = compare(source, export)
            self.assertIn("typeChanges", row)
            self.assertEqual("normalized" in row, other == "b:Other")
        nested = '<Value><Item xsi:type="a:Color">x</Item></Value>'
        exported = nested.replace("<Item ", '<Item xmlns:a="urn:other" ')
        self.assertTrue(compare(nested, exported)["normalized"])
        omitted = rest.Case("Fake.list", "Form", "Value", "List", "x", "", "<Form><List/></Form>",
                            '<Form xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">'
                            '<List><Item xsi:type="T"/></List></Form>')
        body = dict(raw_body="{r,{0}}", exported_xml=omitted.control)
        dropped = rest.measure(omitted, body, body, None)
        self.assertTrue(dropped["omittedChild"])
        self.assertIsNone(dropped["typeChanges"][0]["exported"])
        for source, exported, facet in (
                ("<Type><a:Type>xs:decimal</a:Type></Type>",
                 "<Type><b:Type>xs:decimal</b:Type><b:NumberQualifiers/></Type>", "NumberQualifiers"),
                ("<Title><Text>T</Text></Title>", '<Title formatted="false"><Text>T</Text></Title>', "formatted"),
                ('<Color xsi:type="a:Color">#123456</Color>', "<Color>#123456</Color>", None),
                ("<AssociatedTableElementId>9</AssociatedTableElementId>",
                 '<AssociatedTableElementId xsi:type="xs:string">9:' + str(rest.uuid.uuid4()) +
                 "</AssociatedTableElementId>", "9:")):
            with self.subTest(source=source):
                row = compare(source, exported)
                self.assertNotIn("normalized", row)
                if facet:
                    self.assertIn(facet, str(row["exportAdditions"]))
        for source, export in (("<Size>9.5</Size>", "<Size>9</Size>"),
                               ("<Title><Text>T</Text></Title>", '<Title formatted="false"><Text>X</Text></Title>'),
                               ("<Type><Item>A</Item></Type>", "<Type><Item>A</Item><Item>B</Item></Type>"),
                               ("<Type><Item>A</Item></Type>", "<Type/>"),
                               ("<Size>9</Size>", "<Size>9:" + str(rest.uuid.uuid4()) + "</Size>")):
            self.assertTrue(compare(source, export)["normalized"])

    def test_attribute_with_type_sibling(self):
        source = ('<Form xmlns:v8="urn:core"><Attribute name="ProbeTarget" id="1">'
                  '<Type><v8:Type>xs:decimal</v8:Type></Type></Attribute></Form>')
        case = rest.Case("Attribute.id", "Attribute", "int", "@id", "2", 'id="2"',
                         source, source.replace('id="1"', 'id="2"'))
        def item(n, xml):
            return dict(raw_body='{r,{{' + n + '},"ProbeTarget"}}', exported_xml=xml)
        row = rest.measure(case, item("1", source), item("2", case.variant), None)
        self.assertNotIn("normalized", row)
        self.assertEqual(rest.summarize([row])["status"], "measured")

    def test_type_lexical_prefix(self):
        source = '<Form xmlns:a="urn:example"><Type><Type>a:decimal</Type></Type></Form>'
        case = rest.Case("Form.type", "Form", "TypeDescription", "Type", "a:decimal", "", "<Form/>", source)
        for namespace, changed in (("urn:example", False), ("urn:different", True)):
            exported = source.replace("xmlns:a=", "xmlns:b=").replace("a:decimal", "b:decimal")
            row = rest.measure(case, dict(raw_body="{r,{x}}", exported_xml=case.control),
                               dict(raw_body="{r,{y}}", exported_xml=exported.replace("urn:example", namespace)), None)
            self.assertEqual("normalized" in row, changed)

    def test_noise_paths(self):
        for paths in (["[1]"], ["[1][0][0]"]):
            noise, changes, conflict = rest.split_noise(
                [dict(path="[1][0]", control="a", probe="b")], paths, Mock(fragment="", label="x"))
            self.assertTrue(conflict)
            self.assertEqual(noise, changes)
        cases = [rest.Case("Form.mode", "Form", "Mode", "Mode", "enum_" + label,
                           f"<Mode>{label}</Mode>", "<Form/>", f"<Form><Mode>{label}</Mode></Form>")
                 for label in ("Low", "High")]
        rows = [rest.measure(c, dict(raw_body="{r,{0}}", exported_xml=c.control),
                             dict(raw_body="{r,{" + wire + "}}", exported_xml=c.variant), None,
                             ["[1][0]"]) for c, wire in zip(cases, ("12", "23"))]
        result = rest.summarize(rows)
        self.assertEqual(result["status"], "ambiguous")
        self.assertIn("[1][0]", result["reason"])
        self.assertIn("noise", result["reason"])

    def test_atom_to_list_and_length(self):
        for a, b in (("0", '{1,"q"}'), ("{1,q}", "0")):
            row = self.mode("A", "{r,{s," + a + "}}", "{r,{s," + b + "}}")
            result = rest.summarize([row])
            self.assertEqual(result["status"], "measured_container")
            self.assertEqual(result["containerControl"], a)
            self.assertEqual(result["containerValues"]["enum_A"], b)
            self.assertNotIn("slotPaths", result)
            self.assertEqual(result["wireValuesByPath"], {})
        grow = self.mode("A", "{r,{{a},b}}", "{r,{{a,c},b,other}}")
        self.assertFalse(rest.common_container([grow]))
        self.assertNotIn("slotPaths", rest.summarize([grow]))

    def test_noisy_sibling(self):
        rows = []
        for label in ("A", "B"):
            case = rest.Case("Form.mode", "Form", "Mode", "Mode", label, "", "<Form/>", "<Form/>")
            a = dict(raw_body="{r,{base" + label + ",{0}}}", exported_xml=case.control)
            b = dict(raw_body="{r,{random" + label + ",{1," + label + "}}}", exported_xml=case.variant)
            rows.append(rest.measure(case, a, b, None, ["[1][0]"]))
        result = rest.summarize(rows)
        self.assertEqual(result["status"], "measured_container")
        self.assertEqual(result["containerSlot"], "[1]")
        self.assertEqual(result["containerValues"], {"A": "{1,A}", "B": "{1,B}"})

    def test_incomplete_and_ambiguous(self):
        rows = [self.mode(v, "{r,{x}}", "{r,{" + v + "}}") for v in "ABC"]
        failed = dict(rows.pop(), status="native_error", stage="timeout",
                      reasonClass="timeout", message="timed out")
        result = rest.summarize([failed, *rows])
        self.assertEqual(result["status"], "measured")
        self.assertEqual(result["incomplete"], ["enum_C"])
        self.assertEqual(result["wireValuesByPath"], {"[0]": {"enum_A": "A", "enum_B": "B"}})
        uncertain = dict(failed, status="ambiguous", reason="unresolved")
        self.assertEqual(rest.summarize([*rows, uncertain])["status"], "ambiguous")
        self.assertEqual(rest.summarize([*rows[:1], failed])["status"], "native_error")

    def test_changed_without_export(self):
        row = self.mode("A", "{r,{x}}", "{r,{a}}", "omitted")
        summary = rest.summarize([row])
        self.assertTrue(summary["exportOmitted"])
        self.assertTrue(summary["noRoundTrip"])
        self.assertEqual(summary["status"], "measured")
        unchanged = self.mode("B", "{r,{x}}", "{r,{x}}", "omitted")
        self.assertEqual(rest.summarize([unchanged])["enumMap"], {})

    def test_refused_literal_with_accepted_shape(self):
        good = self.mode("A", "{r,{0}}", "{r,{1}}")
        msg = "Несоответствие свойства и элемента данных XDTO: Свойство: 'Value'"
        bad = dict(good, label="enum_B", xml="<Value>B</Value>", status="refused",
                   message=msg, reasonClass=rest.reason_class(msg))
        result = rest.summarize([good, bad])
        self.assertEqual(result["status"], "measured")
        self.assertEqual(result["enumMap"], {"A": {"[0]": "1"}})
        self.assertEqual(result["probes"]["enum_B"]["reasonClass"], "bad value")
        self.assertNotEqual(rest.reason_class(msg), "unknown property")
        other = dict(bad, xml="<Value><Name>B</Name></Value>")
        self.assertNotEqual(rest.summarize([good, other])["probes"]["enum_B"]["reasonClass"], "bad value")
        for kind in ("PictureSize", "MenuElementPlacementArea", "DataCompositionSettingsViewMode"):
            result = rest.summarize([dict(bad, modelType=kind)])
            self.assertEqual((result["status"], result["reason"]), ("not_probed", "no accepted XML shape"))
            self.assertEqual(result["message"], [msg])
            self.assertEqual(result["reasonClass"], [bad["reasonClass"]])

    def test_omitted_child_in_exported_parent(self):
        case = rest.Case("Form.entry", "Form", "Picture", "List", "A", "<List><Item><Ref>A</Ref></Item></List>",
                         "<Form><List><Item/></List></Form>", "<Form><List><Item><Ref>A</Ref></Item></List></Form>")
        body = dict(raw_body="{r,{z}}", exported_xml=case.control)
        row = rest.measure(case, body, body, None)
        self.assertEqual(rest.summarize([row])["status"], "shape_unproven")
        altered = dict(body, exported_xml=case.variant.replace(">A<", ">B<"))
        self.assertIn("normalized", rest.measure(case, body, altered, None))

    def test_omissions_and_rewrites(self):
        omitted = [self.mode(v, "{r,{0}}", "{r,{0}}", "omitted") for v in ("A", "B")]
        result = rest.summarize(omitted)
        self.assertEqual(result["status"], "shape_unproven")
        self.assertTrue(result["shapesTried"])
        self.assertEqual(result["observedDefaults"], [])
        rewritten = [dict(r, status="measured", xmlExport="present", normalized={"1.5": "1"}) for r in omitted]
        result = rest.summarize(rewritten)
        self.assertEqual(result["status"], "normalized")
        self.assertEqual(result["wireValuesByPath"], {})

    def test_filtered_maps(self):
        base = "{r,{0,a}}"
        good = self.mode("A", base, "{r,{2,a}}")
        changed = dict(self.mode("B", base, "{r,{2,b}}"), normalized={"B": "A"})
        summary = rest.summarize([good, changed])
        self.assertEqual(summary["wireValuesByPath"], {"[0]": {"enum_A": "2"}})
        self.assertEqual(summary["controlWireByPath"], {"[0]": "0"})
        self.assertEqual(summary["normalized"], {"B": "A"})
        self.assertEqual(summary["enumMap"], {"A": {"[0]": "2"}})
        self.assertEqual(summary["status"], "measured")
        self.assertEqual(summary["summary"], "measured_slot")
        boolean = rest.summarize([dict(good, modelType="Boolean", label="true"),
                                  dict(changed, modelType="Boolean", label="false")])
        self.assertEqual(boolean["xorByPath"], {"[0]": {"true": 2}})
        omitted = dict(self.mode("D", base, base, "omitted"), normalized={"D": "A"})
        self.assertEqual(rest.summarize([good, omitted])["observedDefaults"], [])

    def test_explicit_and_multiple_omissions(self):
        base = "{r,{7,9}}"
        rows = [self.mode("A", base, "{r,{7,8}}"), self.mode("B", base, base),
                self.mode("C", base, "{r,{6,9}}")]
        result = rest.summarize(rows)
        self.assertEqual(result["status"], "multi_slot")
        self.assertEqual(result["summary"], "measured_slot")
        self.assertIn("B", result["enumMap"])
        self.assertEqual(result["enumMap"]["B"], {"[0]": "7", "[1]": "9"})
        self.assertEqual(result["enumMap"]["C"], {"[0]": "6", "[1]": "9"})
        self.assertEqual(result["observedDefaults"], [])
        rows.extend(self.mode(label, base, base, "omitted") for label in "DE")
        self.assertEqual(rest.summarize(rows)["observedDefaults"], ["enum_D", "enum_E"])

    def test_outside(self):
        for after, status in (("{r,{b},{y}}", "ambiguous"), ("{r,{b},{x,y}}", "region")):
            with self.subTest(after=after):
                row = BodyTests().row("{r,{a},{x}}", after)
                result = rest.summarize([row])
                self.assertEqual(result["outsideRecord"]["Alpha"], row["outsideRecord"])
                self.assertEqual(result["status"], status)
                self.assertNotEqual(result.get("summary"), "measured_slot")
                self.assertNotIn("containerSlot", result)

    def test_container(self):
        base = "{r,{a,{left,{0},right},z}}"
        rows = [self.mode("A", base, "{r,{a,{left,{1,x},right},z}}"),
                self.mode("B", base, "{r,{a,{left,{2,y,z},right},z}}"),
                self.mode("D", base, base, "omitted")]
        result = rest.summarize(rows)
        self.assertEqual(result["status"], "measured_container")
        self.assertEqual(result["summary"], "measured_container")
        self.assertEqual(result["containerSlot"], "[1][1]")
        self.assertEqual(result["containerControl"], "{0}")
        self.assertEqual(result["containerValues"],
                         {"enum_A": "{1,x}", "enum_B": "{2,y,z}", "enum_D": "{0}"})
        self.assertEqual(result["observedDefaults"], ["enum_D"])
        self.assertEqual(result["probes"]["enum_A"]["diffs"], rows[0]["diffs"])

    def test_unchanged_probe_has_to_confirm_container(self):
        region = self.mode("A", "{r,{{0},x}}", "{r,{{1,v},x}}")
        for other in ("{r,{{2},x}}", "{r,{x}}", "{r,{{0},x,y}}"):
            with self.subTest(other=other):
                row = self.mode("B", other, other)
                result = rest.summarize([region, row])
                self.assertNotIn("containerSlot", result)
                self.assertEqual(result["status"], "region")

    def test_container_preserves_brace_quotes(self):
        row = self.mode("A", "{r,{{0},x}}", '{r,{{1,"a""b"},x}}')
        result = rest.summarize([row])
        self.assertEqual(result["containerValues"]["enum_A"], '{1,"a""b"}')

    def test_no_container(self):
        base = "{r,{{a},{b}}}"
        for variants in (("{r,{{a},{b},c}}",), ("{r,{{a,c},{b,d}}}",),
                         ("{r,{{a,c},{b}}}", "{r,{{a},{b,d}}}"),
                         ("{r,{{a,c},{d}}}",)):
            with self.subTest(variants=variants):
                result = rest.summarize([self.mode(str(i), base, v) for i, v in enumerate(variants)])
                self.assertEqual(result["status"], "region")
                self.assertNotEqual(result.get("summary"), "measured_slot")
                self.assertNotIn("containerSlot", result)

    def test_marker_consensus(self):
        row = BodyTests().row
        base = "{r,{{a},z}}"
        first = [row(base, '{r,{{a,"' + t + '"},z}}', label=t) for t in ("Alpha", "Bravo")]
        for before, after in ((base, '{r,{{a,{x,"C"}},z}}'), (base, '{r,{{a,"C","C"},z}}'),
                              ('{r,{{a},"C"}}', '{r,{{a,"C"},z}}'), (base, '{r,{{a,x},"C"}}')):
            with self.subTest(before=before, after=after):
                third = row(before, after, label="C")
                if after != '{r,{{a,{x,"C"}},z}}':
                    self.assertNotIn("marker", third["diffs"][0])
                self.assertNotIn("[0][1]", rest.summarize(first + [third])["regionPaths"])
        self.assertNotEqual(rest.summarize(first).get("summary"), "measured_slot")

    def test_structured_export_whitespace(self):
        case = rest.Case("Form.title", "Form", "LocalStringMapEntry", "Title", "Alpha",
                         "<Title><Text>Alpha</Text></Title>", "<Form/>",
                         "<Form><Title><Text>Alpha</Text></Title></Form>")
        a = dict(raw_body="{r,{{0}}}", exported_xml=case.control)
        b = dict(raw_body='{r,{{1,"Alpha"}}}',
                 exported_xml="<Form>\n<Title>\n  <Text>Alpha</Text>\n</Title>\n</Form>")
        row = rest.measure(case, a, b, None)
        self.assertNotIn("normalized", row)
        self.assertEqual(rest.summarize([row])["status"], "measured_container")

    def test_no_default_inference_without_storage(self):
        rows = [self.mode(v, "{r,{0}}", "{r,{0}}", "omitted") for v in ("A", "B")]
        result = rest.summarize(rows)
        self.assertEqual(result["observedDefaults"], [])
        self.assertEqual(result["omittedLiterals"], ["enum_A", "enum_B"])

    def test_guard_statuses(self):
        row = BodyTests().row("{r,{a}}", "{r,{b}}")
        other = dict(row, label="C", controlSha256="other")
        self.assertEqual(rest.summarize([row, other])["status"], "ambiguous")
        moved = BodyTests().row('{r,{{41,"ProbeTarget"},x}}', '{r,{x,{41,"ProbeTarget"}}}', "Button")
        self.assertEqual((moved["status"], moved["reason"]), ("ambiguous", "record moved"))
        native = dict(row, status="native_error", message="failure", reasonClass="save")
        for prior in ("control_refused", "ambiguous", "refused", "measured"):
            self.assertEqual(rest.summarize([dict(other, status=prior, reason="bad",
                                                      message="bad", reasonClass="other"), native])["status"], "native_error")


class RecoveryTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)
        self.session = rest.Native(rest.profile("8.5.4." + "9999:2.22", self.path), self.path, 0, 1)
        self.addCleanup(self.session.close)
        self.case = rest.Case("Form.size", "Form", "int", "Size", "7", "<Size>7</Size>",
                              "<Form/>", "<Form><Size>7</Size></Form>")

    def test_split_before_cleaning(self):
        message = ("[WARN] unknown property Configuration\n"
                   "[ERROR] CommonForms/A/Ext/Form.xml:7:12 unknown property Widget\n"
                   "[INFO] access denied in another context\n"
                   "[ERROR] CommonForms/B/Ext/Form.xml:8:1 XDTO\n"
                   "Данные не соответствуют простому типу http://example.test/ns Field")
        self.session.attempt = Mock(return_value=({}, message))
        _, errors = self.session.run_batch({"A": "", "B": ""})
        self.assertIn("7:12 unknown property Widget", errors["A"])
        self.assertNotIn("XDTO", errors["A"])
        self.assertNotIn("Widget", errors["B"])
        self.assertIn("http://example.test/ns Field", errors["B"])
        self.assertNotIn("Configuration", str(errors))
        self.assertEqual(rest.reason_class(errors["B"]), "bad value")
        self.assertEqual(rest.reason_class("XDTO data does not match a simple type"), "bad value")

    def test_file_before_colon_in_message(self):
        name = "Q:" + r"\odd folder\source\Form.xml"
        detail = ". Несоответствие свойства и элемента данных XDTO: Свойство: 'Mode'"
        self.assertEqual(rest.diagnostic(name + detail), "<path>" + detail)

    def test_directory_before_message(self):
        path = "Q:" + r"\odd folder\source"
        self.assertEqual(rest.diagnostic(path + ": unknown property Widget in Form.xml"),
                         "<path>: unknown property Widget in Form.xml")

    def test_unique_hint_can_be_wrong(self):
        forms = {"A": "<Field>Owner</Field>", "B": "<Bad/>", "C": "<Ok/>"}
        def attempt(directory, batch):
            if "B" in batch:
                return {}, "[ERROR] unresolved reference 'Owner'"
            return batch, None
        self.session.attempt = Mock(side_effect=attempt)
        ok, failed = self.session.run_batch(forms)
        self.assertEqual(set(ok), {"A", "C"})
        self.assertEqual(set(failed), {"B"})
        self.assertEqual(self.session.attempt.call_args_list[1].args[1], {"A": forms["A"]})

    def test_timeout_blocks_family_even_inside_batch(self):
        cases = [rest.replace(self.case, host=h, key="Shared.size",
                              control=rest.render("", h, "2.22", "Size", "int", ""),
                              variant=rest.render("", h, "2.22", "Size", "int", self.case.fragment))
                 for h in ("CalendarField", "LabelField", "Button", "ChartField")]
        tried = []
        def attempt(directory, batch):
            if any("<Size>" in x for x in batch.values()):
                tried.append(set(batch))
                if any(c.name in batch for c in cases if c.host.endswith("Field")):
                    raise rest.subprocess.TimeoutExpired([], 1)
            return {n: dict(raw_body='{r,{{41,"ProbeTarget",x}}}', exported_xml=x)
                    for n, x in batch.items()}, None
        self.session.attempt = Mock(side_effect=attempt)
        rows = rest.collect(self.session, cases, self.path, 3)
        self.assertEqual([r["status"] for r in rows],
                         ["native_error", "not_probed", "no_storage_change", "not_probed"])
        for row in (rows[1], rows[3]):
            self.assertEqual((row["reason"], row["hungHost"]), ("hang guard", "CalendarField"))
        self.assertEqual(rest.summarize([rows[1]])["hungHost"], "CalendarField")
        self.assertEqual(sum(len(b) == 1 and cases[1].name in b for b in tried), 0)
        fresh = rest.Native(None, self.path, 0, 1)
        self.addCleanup(fresh.close)
        fresh.attempt = Mock(side_effect=AssertionError)
        resumed = self.path / "resume"
        resumed.mkdir()
        rest.save(resumed / "0.json", rows[:3])
        self.assertEqual(rest.collect(fresh, cases, resumed, 3), rows)
        fresh.attempt.assert_not_called()

    def test_screen_groups_and_resume(self):
        plan = rest.inventory()
        keys = ["AdditionContainer.searchStringAddition", "AdditionContainer.viewStatusAddition",
                "CommandBarHolder.autoCommandBar", "ContextMenuHolder.contextMenu",
                "ExtendedTooltipHolder.extendedTooltip", "TableHolder.autoTable",
                "FormItemContainer.items"]
        hosts = ["InputField", "LabelField", "Button"]
        cases = rest.generate({k: dict(plan[k], hosts=hosts) for k in keys}, "2.22", rest.domains())
        extra = dict(plan["CommandBarHolder.showCommandBar"], hosts=hosts)
        cases.extend(rest.generate({"CommandBarHolder.showCommandBar": extra}, "2.22", rest.domains()))
        hinted = (keys[-1], "Button")
        calls = []
        def attempt(directory, forms):
            name, = forms
            c = self.session.form_cases[name]
            calls.append((c.key, c.host, forms[name] == c.control))
            if forms[name] == c.variant and c.host == "Button":
                return {}, "unknown property"
            return {name: dict(raw_body="{r}", exported_xml=forms[name])}, None
        self.session.meter(self.path / "calls.json")
        self.session.attempt = attempt
        rest.screen(self.session, cases, {hinted})
        self.assertEqual(calls[0][:2], hinted)
        self.assertCountEqual(calls, [(k, h, control) for k in keys for h in ("InputField", "Button")
                                      for control in (True, False)])
        self.assertTrue(all(control == (i % 2 == 0) for i, (_, _, control) in enumerate(calls)))
        self.assertFalse(self.session.hangs)
        fresh = rest.Native(None, self.path, 0, 1)
        self.addCleanup(fresh.close)
        fresh.meter(self.path / "calls.json")
        fresh.attempt = Mock(side_effect=AssertionError)
        rest.screen(fresh, cases, {hinted})
        fresh.run_batch = Mock(side_effect=lambda forms: ({}, dict.fromkeys(forms, "unknown property")))
        rows = list(rest.paired(fresh, cases))
        self.assertEqual({r["status"] for r in rows}, {"control_refused"})

    def test_split_prioritizes_unseen_variants(self):
        cases = [rest.replace(self.case, key="Form." + k) for k in ("a", "b", "c", "d")]
        self.session.form_cases = {c.name: c for c in cases}
        calls = []
        def attempt(directory, forms):
            calls.append(list(forms))
            if len(forms) == 4 and self.case.variant in forms.values():
                raise rest.subprocess.TimeoutExpired([], 1)
            return dict.fromkeys(forms, {}), None
        self.session.attempt = attempt
        self.session.run_batch({c.name: c.variant for c in cases[:3]})
        self.session.run_batch({c.name: c.control for c in cases})
        self.session.run_batch({c.name: c.variant for c in cases})
        self.assertEqual(calls[3], [cases[-1].name])

    def test_child_exit_deadline(self):
        child = MagicMock(returncode=None)
        child.__enter__.return_value = child
        child.communicate.side_effect = child.wait.side_effect = rest.subprocess.TimeoutExpired([], 1)
        with patch.object(rest.subprocess, "Popen", return_value=child), \
                self.assertRaisesRegex(RuntimeError, "child"):
            self.session.run_batch({"Bad": self.case.control})
        child.kill.assert_called_once()
        self.assertEqual(child.wait.call_count, 2)
        self.assertLessEqual(child.wait.call_args.kwargs["timeout"], 10)
        self.assertEqual(self.session.calls, 1)

    def test_batch_cleanup_retries_until_released(self):
        remove = rest.shutil.rmtree
        attempts = []
        def release(path, *args, **kwargs):
            attempts.append(path)
            if len(attempts) <= 3:
                raise PermissionError("in use")
            return remove(path, *args, **kwargs)
        self.session.attempt = Mock(return_value=({"Good": {}}, None))
        with patch.object(rest.shutil, "rmtree", side_effect=release), \
                patch.object(rest.time, "sleep") as sleep, \
                patch.object(sys, "stderr", rest.io.StringIO()) as err:
            self.assertEqual(self.session.run_batch({"Good": ""}), ({"Good": {}}, {}))
        self.assertEqual(sleep.call_count, 3)
        self.assertEqual(attempts, [self.session.attempt.call_args.args[0]] * 4)
        self.assertFalse(attempts[0].exists())
        self.assertEqual(err.getvalue(), "")

    def test_busy_batch_and_close_warn_and_return(self):
        self.session.attempt = Mock(return_value=({"Good": {}}, None))
        for close in (False, True):
            with self.subTest(close=close), patch.object(rest, "time") as clock, \
                    patch.object(rest.shutil, "rmtree", side_effect=PermissionError("in use")), \
                    patch.object(sys, "stderr", rest.io.StringIO()) as err:
                clock.monotonic.side_effect = lambda: sum(c.args[0] for c in clock.sleep.call_args_list)
                if close:
                    self.session.close()
                    path = self.session.root
                else:
                    self.assertEqual(self.session.run_batch({"Good": ""}), ({"Good": {}}, {}))
                    path = self.session.attempt.call_args.args[0]
                self.assertTrue(path.exists())
                self.assertEqual(clock.monotonic(), 1 if close else 60)
                self.assertTrue(all(0 < c.args[0] <= 1 for c in clock.sleep.call_args_list))
                line, = err.getvalue().splitlines()
                self.assertIn("warning", line.lower())
                self.assertIn(str(path), line)

    def test_cleanup_preserves_original_exception(self):
        self.session.attempt = Mock(side_effect=ValueError("original"))
        with patch.object(rest.shutil, "rmtree", side_effect=OSError("cleanup failed")), \
                patch.object(sys, "stderr", rest.io.StringIO()), \
                self.assertRaisesRegex(ValueError, "original"):
            try:
                self.session.run_batch({"Bad": ""})
            finally:
                self.session.close()

    def test_timeout_cleanup_retries_and_stops(self):
        db = self.session.root / "db"
        db.mkdir()
        locked = PermissionError("file in use")
        remove = rest.shutil.rmtree
        attempts = []
        def release(path, *args, **kwargs):
            if path == db and db.exists():
                attempts.append(path)
                if len(attempts) == 1:
                    raise locked
            return remove(path, *args, **kwargs)
        def expire(directory, forms):
            if forms:
                raise rest.subprocess.TimeoutExpired([], 1)
            self.assertFalse(db.exists())
            return {}, None
        self.session.attempt = Mock(side_effect=expire)
        with patch.object(rest.shutil, "rmtree", side_effect=release):
            self.session.run_batch({"Bad": ""})
        self.assertEqual(len(attempts), 2)
        db.mkdir()
        self.session.attempt.reset_mock()
        def busy(path, *args, **kwargs):
            if path == db:
                raise locked
            return remove(path, *args, **kwargs)
        with patch.object(rest.shutil, "rmtree", side_effect=busy), \
                patch.object(rest.time, "monotonic", side_effect=[0, 11]), \
                self.assertRaisesRegex(RuntimeError, "database"):
            self.session.run_batch({"Bad": ""})
        self.session.attempt.assert_called_once()

    def test_eta_excludes_timeouts(self):
        def batch(forms):
            self.session.calls += 1
            self.session.seconds += 2
            return {n: dict(raw_body="{r}", exported_xml=x) for n, x in forms.items()}, {}
        self.session.run_batch = batch
        self.session.calls = self.session.timeouts = 3
        self.session.seconds = self.session.timeout_seconds = 180
        cases = [self.case, rest.replace(self.case, key="Form.other")]
        with patch.object(sys, "stdout", rest.io.StringIO()) as out:
            rest.collect(self.session, cases, self.path, 1, progress=True)
        self.assertIn("3 timeouts", out.getvalue())
        self.assertIn("2.00 s/call, ETA 4s", out.getvalue())

    def test_interrupted_isolation(self):
        self.session.archive = rest.Archive(self.path)
        self.session.meter(self.path / "calls.json")
        case = rest.replace(self.case, host="CalendarField")
        self.session.form_cases = {case.name: case}
        self.session.attempt = Mock(side_effect=[rest.subprocess.TimeoutExpired([], 1), InterruptedError()])
        with self.assertRaises(InterruptedError):
            self.session.run_batch({case.name: case.variant})
        fresh = rest.Native(None, self.path, 0, 1)
        self.addCleanup(fresh.close)
        fresh.archive = rest.Archive(self.path)
        fresh.meter(self.path / "calls.json")
        fresh.attempt = Mock(side_effect=AssertionError)
        row, = rest.paired(fresh, [rest.replace(case, host="LabelField")])
        self.assertEqual((row["reason"], row["hungHost"]), ("hang guard", "CalendarField"))

        original, = rest.paired(fresh, [case])
        self.assertEqual((original["status"], original["stage"], original["hungSide"]),
                         ("native_error", "timeout", "variant"))
        self.assertEqual(row["hungSide"], "variant")
        self.assertIn("exceeded", original["message"])

    def test_screen_reuses_success_in_domain(self):
        case = rest.replace(self.case, kind="Table")
        self.session.archive = rest.Archive(self.path)
        self.session.meter(self.path / "calls.json")
        def ok(_, forms):
            return {n: dict(raw_body="{r,{x}}", exported_xml=x) for n, x in forms.items()}, None
        self.session.attempt = Mock(side_effect=ok)
        rest.screen(self.session, [case], set())
        row, = rest.collect(self.session, [case], self.path, 1)
        self.assertEqual(row["status"], "no_storage_change")
        self.assertEqual(self.session.attempt.call_count, 2)

    def test_retry_screen_and_guard(self):
        first = rest.replace(self.case, kind="Table")
        second = rest.replace(first, label="13", variant=first.variant.replace("7", "13"))
        cases = [first, second]
        session = self.session
        session.meter(self.path / "calls.json")
        session.attempt = Mock(side_effect=[rest.subprocess.TimeoutExpired([], 1), ({}, None)])
        rest.screen(session, cases, set())
        rows = rest.collect(session, cases, self.path, 1)
        self.assertEqual([r["status"] for r in rows], ["native_error", "not_probed"])
        self.assertEqual([r["hungSide"] for r in rows], ["control", "control"])
        session.retry_timeouts()
        self.assertFalse(session.hangs or session.screened or session.screen_timeouts)
        session.attempt = lambda _, forms: ({n: dict(raw_body="{r,{a}}", exported_xml=x)
                                             for n, x in forms.items()}, None)
        rest.screen(session, cases, set())
        rows = rest.collect(session, cases, self.path, 1, retry_errors=True)
        self.assertEqual([r["status"] for r in rows], ["no_storage_change"] * 2)

    def test_kill_spends_database_recovery_time(self):
        child = MagicMock(returncode=None)
        def wait(timeout):
            if child.wait.call_count == 1:
                raise rest.subprocess.TimeoutExpired([], timeout)
            child.returncode = -1
            clock.monotonic.return_value += 9
        child.wait.side_effect = wait
        with patch.object(rest.subprocess, "Popen", return_value=child), patch.object(rest, "time") as clock, \
                patch.object(self.session, "reset", side_effect=PermissionError):
            clock.monotonic.return_value = 10
            def advance(duration):
                clock.monotonic.return_value += duration
            clock.sleep.side_effect = advance
            with self.assertRaisesRegex(RuntimeError, "still busy"):
                self.session.run_batch({"Bad": self.case.control})
            self.assertAlmostEqual(clock.monotonic(), 20)

    def test_shared_recovery_deadline(self):
        self.session.recovery_deadline = 10
        with patch.object(rest, "time") as clock, patch.object(self.session, "reset", side_effect=PermissionError):
            clock.monotonic.side_effect = [9.95, 10, 21]
            with self.assertRaisesRegex(RuntimeError, "still busy"):
                self.session.reset_after_timeout()
            clock.sleep.assert_called_once()
            self.assertAlmostEqual(clock.sleep.call_args.args[0], 0.05)

    def test_reference_budget(self):
        self.session.limit = 0
        self.session.counter = self.path / "calls.json"
        result = rest.compare_reference(self.session, rest.read(rest.MATRIX)["platforms"][0], self.path)
        self.assertGreaterEqual(len(result["skipped"]), 60)
        self.assertEqual(result["probes"], 0)
        self.assertEqual(result["features"], [])
        self.assertFalse((self.path / "noise.json").exists())

    def test_cached_calibration(self):
        rest.save(self.path / "noise.json", {"Form": dict(status="accepted", paths=["[1][0]"])})
        rest.load_calibration(self.session, [self.case], self.path, False)
        self.assertEqual(self.session.noise, rest.read(self.path / "noise.json"))

    def test_unnamed(self):
        forms = {"First": "<Mode>Normal</Mode>", "Second": "<Mode>NormalPlus</Mode>",
                 "Third": "<Ref>Data.Cell</Ref>", "Fourth": '<Field name="FieldX"/>'}
        self.session.attempt = Mock(side_effect=[
            ({}, "[ERROR] Отображение лексического значения 'Normal' в значение типа Mode\n"
             "[ERROR] Неверный путь к полю - Data.Cell\n[ERROR] unresolved reference 'FieldX'"),
            ({}, "[ERROR] Отображение лексического значения 'Normal' в значение типа Mode"),
            ({}, "[ERROR] unresolved reference 'FieldX'"),
            ({}, "[ERROR] Неверный путь к полю - Data.Cell"),
            ({"Second": "ok"}, None)])
        ok, errors = self.session.run_batch(forms)
        self.assertEqual(self.session.attempt.call_args.args[1], {"Second": forms["Second"]})
        self.assertEqual(ok, {"Second": "ok"})
        self.assertEqual(rest.reason_class(errors["First"]), "bad value")
        self.assertEqual(rest.reason_class(errors["Third"]), "unresolved reference")
        self.assertNotIn("FieldX", errors["Third"])
        self.assertEqual(set(errors), {"First", "Third", "Fourth"})

    def test_type_disambiguates_literal(self):
        forms = {"Bad": "<Mode>Normal</Mode>", "Good": "<View>Normal</View>"}
        message = "[ERROR] Отображение лексического значения 'Normal' в значение типа 'ModeKind'"
        self.session.form_types = {"Bad": "ModeKind", "Good": "ViewKind"}
        self.session.attempt = Mock(side_effect=[({}, message), ({}, message), ({"Good": "ok"}, None)])
        ok, failed = self.session.run_batch(forms)
        self.assertEqual(set(ok), {"Good"})
        self.assertEqual(set(failed), {"Bad"})
        self.assertEqual(self.session.attempt.call_count, 3)
        self.assertEqual(self.session.attempt.call_args_list[1].args[1], {"Bad": forms["Bad"]})

    def test_unsigned_exit_with_diagnostic(self):
        for code in (2**32 - 1, -1):
            for text, refused in (("[ERROR] invalid value", True),
                                  ("[ERROR] ", False), ("[WARN] bad value", False)):
                with self.subTest(code=code, text=text), tempfile.TemporaryDirectory(dir=self.path) as tmp:
                    self.session.crashes = 0
                    result = rest.subprocess.CompletedProcess([], code, "", text)
                    with patch.object(rest.Native, "launch", return_value=result):
                        if refused:
                            _, error = self.session.attempt(Path(tmp), {"X": self.case.control})
                            self.assertIn(text, error)
                            self.assertEqual(self.session.crashes, 0)
                        else:
                            with self.assertRaises(rest.NativeError):
                                self.session.attempt(Path(tmp), {"X": self.case.control})
                            self.assertEqual(self.session.crashes, 1)

    def test_duplicate_import_summary(self):
        a = "CommonForms/A/Ext/Form.xml invalid value Alpha"
        b = "CommonForms/B/Ext/Form.xml invalid value Bravo"
        message = ("[ERROR] " + a + "\n[ERROR] " + b +
                   "\n[ERROR] Импорт конфигурации из XML завершен с ошибкой " + a)
        self.session.attempt = Mock(return_value=({}, message))
        _, errors = self.session.run_batch({"A": "", "B": ""})
        self.assertEqual(set(errors), {"A", "B"})
        self.assertEqual(errors["A"].count("Alpha"), 1)
        self.assertNotIn("Bravo", errors["A"])
        self.assertEqual(errors["B"].count("Bravo"), 1)

    def test_unnamed_export_prioritizes_host_and_property(self):
        trials = []
        cases = [rest.replace(self.case, key="Button.parameter", host="Button", kind="Value",
                              tag="Parameter", label=v) for v in ("7", "8", "9")]
        safe = [rest.replace(self.case, key=h + "." + t, host=h, kind=k, tag=t)
                for h, t, k in (("Button", "Width", "int"), ("Form", "Parameter", "Value"),
                                ("Button", "Title", "String"), ("Form", "Height", "int"),
                                ("Parameter", "Type", "TypeDescription"))]
        def attempt(directory, batch):
            trials.append(set(batch))
            if any(c.name in batch for c in cases):
                raise rest.NativeError("export", "[ERROR] unexpected type of form\nbutton   parameter")
            return batch, None
        self.session.attempt = Mock(side_effect=attempt)
        self.session.form_cases = {c.name: c for c in cases + safe}
        ok, bad = self.session.run_batch({c.name: c.variant for c in safe + cases[:2]})
        self.assertEqual(set(ok), {c.name for c in safe})
        self.assertEqual(set(bad), {c.name for c in cases[:2]})
        self.assertTrue(trials[1] <= set(bad))
        self.assertLessEqual(len(trials), 5)
        trials.clear()
        self.session.run_batch({c.name: c.variant for c in safe + cases[2:]})
        self.assertIn({cases[2].name}, trials)
        self.assertFalse(any(cases[2].name in trial and len(trial) > 1 for trial in trials))

    def test_native_semantic_error(self):
        for text in ("Неверный путь к полю - Data.Cell",
                     "Отображение лексического значения 'Normal' в значение типа Mode"):
            with self.subTest(text=text):
                self.session.invoke = Mock(return_value=rest.subprocess.CompletedProcess([], 1, "", "[ERROR] " + text))
                _, errors = self.session.run_batch({"P": self.case.control})
                self.assertIsInstance(errors["P"], str)

    def test_baseline_no_checkpoint(self):
        self.session.attempt = Mock(side_effect=rest.NativeError("export", "exit 17"))
        with self.assertRaisesRegex(RuntimeError, "environment"):
            rest.collect(self.session, [self.case], self.path, 1)
        self.assertEqual(self.session.attempt.call_count, 2)
        self.assertEqual(self.session.attempt.call_args.args[1], {})
        self.assertFalse((self.path / "0.json").exists())

    def test_consecutive_crashes(self):
        for error in (rest.subprocess.TimeoutExpired([], 1), rest.subprocess.CompletedProcess([], 17, "", "")):
            with self.subTest(error=error):
                self.session.calls = 0
                with patch.object(rest.Native, "launch", side_effect=[error] * 7):
                    with self.assertRaisesRegex(RuntimeError, "environment"):
                        self.session.run_batch({f"F{i}": self.case.control for i in range(32)})
                self.assertEqual(self.session.calls, 6)

    def test_healthy_baseline_once(self):
        def attempt(directory, forms):
            if forms:
                raise rest.NativeError("export", "failed")
            return {}, None
        self.session.attempt = Mock(side_effect=attempt)
        _, errors = self.session.run_batch({"A": "", "B": ""})
        self.assertEqual([e.stage for e in errors.values()], ["export", "export"])
        self.assertEqual(sum(not call.args[1] for call in self.session.attempt.call_args_list), 1)

    def test_retry_and_hash(self):
        cases = [self.case, rest.replace(self.case, key="Form.other")]
        def ok(forms):
            return {n: dict(raw_body="{r,{bag}}", exported_xml=x) for n, x in forms.items()}, {}
        session = Mock()
        session.run_batch.side_effect = ok
        rows = rest.collect(session, cases, self.path, 1)
        file = self.path / "1.json"
        rest.save(file, [dict(rows[1], inputSha256="invalid")])
        with self.assertRaisesRegex(ValueError, "inputs changed"):
            rest.collect(session, cases, self.path, 1)
        rest.save(file, [dict(rows[1], status="native_error")])
        session.run_batch.reset_mock()
        fresh = rest.collect(session, cases, self.path, 1, retry_errors=True)
        self.assertEqual(fresh, rows)
        self.assertEqual(len(session.run_batch.call_args_list), 2)
        self.assertEqual(set(session.run_batch.call_args.args[0]), {cases[1].name})
        self.assertEqual(rest.read(file), [rows[1]])


class RepresentativeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cases = rest.generate(rest.inventory(), "2.22", rest.domains())
        cls.pilot = rest.pilot_cases(cls.cases)

    def test_representative_literals(self):
        scale = [c.label for c in self.pilot if c.key == "Form.scale"]
        self.assertEqual(len(scale), 2)
        self.assertTrue(all(v.isdecimal() for v in scale))
        pictures = [c for c in self.cases if c.kind == "Picture"]
        self.assertTrue(any("StdPicture.Print" in c.fragment for c in pictures))
        self.assertFalse(any("StdPicture.Add<" in c.fragment for c in pictures))
        for kind, expected in (("PictureSize", {"Stretch", "Proportionally"}),
                               ("DataCompositionSettingsViewMode", {"All", "QuickAccess"})):
            self.assertEqual({c.label[5:] for c in self.pilot if c.kind == kind}, expected)

    def test_links_resolve_in_control(self):
        for key in ("InputFieldExtInfo.choiceParameterLinks", "FormChoiceParameterLink.datapath"):
            cases = [c for c in self.cases if c.key == key]
            paths = set()
            for c in cases:
                attrs = {x.get("name"): x for x in rest.ET.fromstring(c.control).findall(".//{*}Attribute")}
                for xml in (c.control, c.variant):
                    for link in rest.ET.fromstring(xml).findall(".//{*}Link"):
                        path = link.findtext("{*}DataPath")
                        paths.add(path)
                        root, _, column = path.partition(".")
                        self.assertIn(root, attrs)
                        if column:
                            self.assertIn(column, {x.get("name") for x in attrs[root].findall(".//{*}Column")})
            self.assertTrue(any("." in path for path in paths))
            self.assertGreaterEqual(len({p for p in paths if "." not in p}), 2)

    def test_border(self):
        self.assertEqual({xml for _, xml in rest.scalar("Border", "Border", {})},
                         {'<Border ref="0"/>', '<Border ref="style:ControlBorder"/>'})

    def test_nested_table(self):
        selected = [c for c in self.pilot if c.kind in ("Addition", "AutoCommandBar")]
        self.assertTrue(selected)
        for case in selected:
            self.assertEqual(case.host, "Table")
            node = rest.target(rest.ET.fromstring(case.variant), case.host)
            child, = node.findall("{*}" + case.tag)
            if case.kind == "Addition":
                self.assertEqual(child.findtext("{*}AdditionSource/{*}Item"), node.get("name"))
                self.assertIsNotNone(child.find("{*}ContextMenu"))
            self.assertNotEqual(case.control, case.variant)
        dangerous = [c for c in self.cases if c.host == "InputField" and c.kind in ("Addition", "AutoCommandBar")]
        session = Mock()
        rows = list(rest.paired(session, dangerous))
        self.assertTrue(rows)
        self.assertTrue(all(r["status"] == "not_probed" and r["reason"] for r in rows))
        session.run_batch.assert_not_called()

    def test_pair_selection(self):
        expected = {(c.key.split(".")[0], c.kind) for c in self.cases}
        groups = {}
        for c in self.pilot:
            groups.setdefault((c.key.split(".")[0], c.kind), []).append(c)
        self.assertEqual(set(groups), expected)
        for pair, cases in groups.items():
            with self.subTest(pair=pair):
                self.assertEqual(len({(c.key, c.host) for c in cases}), 1)
                self.assertEqual(len({c.fragment for c in cases}), 2)
        self.assertEqual({rest.ET.fromstring(c.variant).find(".//{*}Parameter").get(
            "{http://www.w3.org/2001/XMLSchema-instance}type") for c in groups["Button", "Value"]},
            {"xs:decimal", "xs:string"})
        self.assertEqual({c.label for c in groups["FormCommand", "AdjustableBoolean"]}, {"true", "false"})
        for c in groups["FormCommand", "AdjustableBoolean"]:
            self.assertIn("<xr:Common>", c.fragment)
            self.assertFalse(any("<Use>true" in alt.fragment or "<Use>false" in alt.fragment
                                 for alt in c.alternatives))
        for kind in ("LocalStringMapEntry", "Picture"):
            for c in groups["Form", kind]:
                form = rest.ET.fromstring(c.variant)
                self.assertIsNotNone(form.find("{*}" + c.tag))
                self.assertTrue(c.tag.startswith("CreateButtonsGroup"))
                self.assertEqual(c.evidence, "candidate")

    def test_distinguishable_values(self):
        for kind in ("String", "ChoiceParameterLinks"):
            values = [c.fragment for c in self.pilot if c.kind == kind or c.tag == kind]
            self.assertTrue(values)
            self.assertEqual(len(values), len(set(values)))
        names = [c.label for c in self.pilot if c.kind == "String"]
        self.assertEqual(len(names), len(set(names)))


class MatchedTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        plan = rest.inventory()
        cls.cases = rest.generate({k: plan[k] for k in ("Form.interfaceType", "Button.onlyInAllActions")},
                                  "2.22", rest.domains())

    def test_defaults_across_boundaries(self):
        session = Mock()
        def batch(forms):
            ok, errors = {}, {}
            for n, xml in forms.items():
                case = next(c for c in self.cases if c.name == n)
                if case.label == "enum_Standard" and xml == case.variant:
                    errors[n] = "bad value"
                    continue
                changed = xml == case.variant and case.label in ("true", "enum_Taxi")
                value = "b" if changed else "a"
                body = "{r,{" + value + "}}" if case.host == "Form" else '{r,{41,"ProbeTarget",' + value + '}}'
                ok[n] = dict(raw_body=body, exported_xml=xml if changed else case.control)
            return ok, errors
        session.run_batch.side_effect = batch
        with tempfile.TemporaryDirectory() as tmp:
            rows = rest.collect(session, self.cases, Path(tmp), 1)
        for h, default in (("Button", "false"), ("Form", "enum_Any")):
            with self.subTest(host=h):
                group = [r for r in rows if r["hostKind"] == h]
                result = rest.summarize(group)
                self.assertEqual(result["observedDefaults"], [default])
                self.assertTrue(all(len(r["attempts"]) == 1 for r in group))
                self.assertEqual(result["probes"][default]["status"], "no_storage_change")
                if h == "Form":
                    self.assertEqual(result["probes"]["enum_Standard"]["status"], "refused")
                    self.assertEqual(result["enumMap"], {"Any": {"[0]": "a"}, "Taxi": {"[0]": "b"}})

    def test_unchanged_control_is_not_kept(self):
        session = Mock()
        def batch(forms):
            return {n: dict(raw_body="{r,{z}}", exported_xml="<Form><InterfaceType>Any</InterfaceType></Form>")
                    for n in forms}, {}
        session.run_batch.side_effect = batch
        rows = list(rest.paired(session, [c for c in self.cases if c.host == "Form"]))
        self.assertTrue(all(r["status"] == "not_probed" and len(r["attempts"]) == 2 for r in rows))

    def test_per_control_calibration(self):
        case = next(c for c in self.cases if c.host == "Form")
        extra = rest.replace(case, control="<Form><Extra/></Form>", variant="<Form><Extra/><Mode/></Form>",
                             key="Form.more", evidence="repository", alternatives=())
        session = Mock()
        session.profile.xml_version = "2.22"
        def batch(forms):
            return {n: dict(raw_body="{r,{" + (n if "Extra" in xml else "z") + "}}", exported_xml=xml)
                    for n, xml in forms.items()}, {}
        session.run_batch.side_effect = batch
        noise = rest.calibrate(session, [case, extra])
        digest = rest.fo.sha256_text(extra.control)
        self.assertEqual(noise["Form"]["paths"], [])
        self.assertEqual(noise["Form"]["byControl"][digest]["paths"], ["[1][0]"])
        seen = [v for call in session.run_batch.call_args_list for v in call.args[0].values()]
        self.assertEqual(seen.count(extra.control), 3)
        session.noise["Form"]["byControl"][digest] = dict(status="native_error", reasonClass="save",
                                                         message="broken", paths=[])
        row, = rest.paired(session, [extra])
        self.assertEqual(row["status"], "native_error")
        self.assertIn("calibration", row["reason"])

    def test_noisy_probe(self):
        for value, body in (("7", "7"), ("true", "1"), ("Label", '"Label"'),
                            ("7", "{0,7}"), ("7", "{x}")):
            with self.subTest(body=body):
                fragment = f"<Mode>{value}</Mode>"
                case = rest.Case("Form.mode", "Form", "String", "Mode", value, fragment,
                                 "<Form/>", "<Form>" + fragment + "</Form>")
                a = dict(raw_body="{r,{0}}", exported_xml=case.control)
                b = dict(raw_body="{r,{" + body + "}}", exported_xml=case.variant)
                row = rest.measure(case, a, b, None, ["[1][0]"])
                self.assertEqual(row["status"], "ambiguous")
                self.assertIn("noise", row["reason"])
                self.assertEqual(row["noise"][0]["probe"], body)
                self.assertEqual(rest.summarize([row])["status"], "ambiguous")

    def test_calibration_entry_missing(self):
        case = next(c for c in self.cases if c.host == "Form")
        session = Mock()
        session.noise = {"Button": {"status": "accepted", "paths": []}}
        session.run_batch.side_effect = lambda forms: (
            {n: dict(raw_body="{r,{z}}", exported_xml=xml) for n, xml in forms.items()}, {})
        row, = rest.paired(session, [case])
        self.assertEqual(row["status"], "ambiguous")
        self.assertIn("calibration", row["reason"])

    def test_structural_noise(self):
        session = Mock()
        session.profile.xml_version = "2.22"
        def batch(forms):
            return {n: dict(raw_body="{r,{{a,b},z}}" if n.startswith("Alias") else "{r,{{a},{z}}}")
                    for n in forms}, {}
        session.run_batch.side_effect = batch
        case = next(c for c in self.cases if c.host == "Form")
        result = rest.calibrate(session, [case])["Form"]
        self.assertEqual(result["paths"], [])
        self.assertEqual(result["unstable"], ["[1][0]", "[1][1]"])
        a = dict(raw_body="{r,{{a},{z}}}", exported_xml=case.control)
        b = dict(raw_body="{r,{{a,b},{z}}}", exported_xml=case.variant)
        row = rest.measure(case, a, b, None, result)
        self.assertEqual(row["status"], "ambiguous")
        self.assertEqual(row["noise"][0]["kind"], "region")
        self.assertIn("noise", row["reason"])

    def test_form_content_omission_is_not_default(self):
        changed = BodyTests().row("{r,{a}}", "{r,{b}}")
        omitted = BodyTests().row("{r,{a}}", "{r,{a}}", label="B")
        for kind in ("Picture", "LocalStringMapEntry"):
            result = rest.summarize([dict(r, modelType=kind) for r in (changed, omitted)])
            self.assertEqual(result["observedDefaults"], [])

    def test_all_shapes_omitted(self):
        cases = [c for c in self.cases if c.host == "Form"]
        session = Mock()
        session.run_batch.side_effect = lambda forms: (
            {n: dict(raw_body="{r,{x}}", exported_xml=cases[0].control) for n in forms}, {})
        result = rest.summarize(list(rest.paired(session, cases)))
        self.assertEqual(result["status"], "shape_unproven")
        self.assertEqual(set(result["shapesTried"]), {"InterfaceType", "@InterfaceType"})
        self.assertTrue(all(len(v["attempts"]) == 2 for v in result["probes"].values()))

    def test_omitted_change_prevents_fallback(self):
        case = next(c for c in self.cases if c.host == "Form")
        session = Mock()
        session.run_batch.side_effect = lambda forms: (
            {n: dict(raw_body="{r,{x}}" if x == case.variant else "{r,{z}}",
                     exported_xml=case.control) for n, x in forms.items()}, {})
        row, = rest.paired(session, [case])
        self.assertEqual(row["status"], "measured")
        self.assertTrue(row["exportOmitted"])
        self.assertEqual(session.run_batch.call_count, 2)

    def test_ambiguous_stops_fallback(self):
        case = next(c for c in self.cases if c.host == "Form")
        session = Mock()
        session.run_batch.side_effect = lambda forms: (
            {n: dict(raw_body="{r,{x}," + ("a" if x == case.control else "b") + "}",
                     exported_xml=case.control) for n, x in forms.items()}, {})
        row, = rest.paired(session, [case])
        self.assertEqual(row["status"], "ambiguous")
        self.assertEqual(session.run_batch.call_count, 2)

    def test_ambiguous_calibration_blocks_fallback_without_changes(self):
        case = next(c for c in self.cases if c.host == "Form")
        session = Mock()
        session.noise = {"Button": dict(status="accepted", paths=[])}
        session.run_batch.side_effect = lambda forms: (
            {n: dict(raw_body="{r,{x}}", exported_xml=case.control) for n in forms}, {})
        row, = rest.paired(session, [case])
        self.assertEqual(row["status"], "ambiguous")
        self.assertEqual(len(row["attempts"]), 1)
        self.assertEqual(session.run_batch.call_count, 2)

    def test_fallback_replaces_successful_control(self):
        key = "FormTypeLink.datapath"
        case = rest.generate({key: rest.inventory()[key]}, "2.22", rest.domains())[0]
        alt, = case.alternatives
        session = Mock()
        def batch(forms):
            return {n: dict(raw_body='{r,{{41,"ProbeTarget",' + ("new" if "<LinkByType>" in x else "old") + '}}}',
                            exported_xml=x if "<LinkByType>" in x else case.control)
                    for n, x in forms.items()}, {}
        session.run_batch.side_effect = batch
        row, = rest.paired(session, [case])
        self.assertEqual(row["diffs"], [])
        self.assertEqual(session.run_batch.call_args_list[2].args[0][case.name], alt.control)
        self.assertEqual(row["controlSha256"], rest.fo.sha256_text(alt.control))

    def test_shape_kept_on_second_attempt_for_all(self):
        cases = [c for c in self.cases if c.host == "Form"]
        session = Mock()
        def batch(forms):
            return {n: dict(raw_body="{r,{b}}" if 'InterfaceType="Taxi"' in xml else "{r,{a}}",
                            exported_xml=xml if 'InterfaceType="Taxi"' in xml else cases[0].control)
                    for n, xml in forms.items()}, {}
        session.run_batch.side_effect = batch
        rows = list(rest.paired(session, cases))
        self.assertEqual({r["xmlTag"] for r in rows}, {"@InterfaceType"})
        self.assertEqual(rest.summarize(rows)["observedDefaults"], ["enum_Any", "enum_Standard"])
        self.assertTrue(all(len(r["attempts"]) == 2 for r in rows))


class ReplayBudgetTests(unittest.TestCase):
    def test_full_plan_cost(self):
        cases = rest.generate(rest.inventory(), "2.20", rest.domains())
        run_calls, _ = rest.call_estimate(cases, 75)
        records = [dict(hostKind=g[0].host, feature=g[0].key, status="measured_container")
                   for g in rest.families(cases)]
        sample = rest.sample(records)
        chosen = [c for c in cases if (c.host, c.key) in sample]
        batches = rest.replay_batches(chosen, 30)
        self.assertGreaterEqual(len({b[0].key for b in batches if len(b) == 1}), 30)
        self.assertEqual(Counter(c.name for c in chosen), Counter(c.name for b in batches for c in b))
        self.assertTrue(any(len(b) > 1 for b in batches))
        for batch in batches:
            self.assertEqual(len(batch), len({c.host for c in batch}))
            self.assertEqual(len(batch), len({c.key for c in batch}))
            self.assertEqual(len({c.kind == "FunctionalOption" for c in batch}), 1)
        _, reference = rest.reference_cases(rest.read(rest.MATRIX)["platforms"][0])
        reference_batches = rest.replay_batches(reference, 0)
        self.assertLessEqual(6 * (len(batches) + len(reference_batches) + 1), run_calls)

    def test_preselected_default(self):
        key = "Form.interfaceType"
        cases = rest.generate({key: rest.inventory()[key]}, "2.22", rest.domains())
        case = next(c for c in cases if c.label == "enum_Any")
        expected = dict(inputSha256=rest.fo.sha256_text(case.variant), controlSha256=rest.fo.sha256_text(case.control))
        session = Mock()
        session.run_batch.side_effect = lambda forms: (
            {n: dict(raw_body="{r,{a}}", exported_xml=case.control) for n in forms}, {})
        row, = rest.paired(session, [rest.replay_case(case, expected)])
        self.assertEqual(row["status"], "no_storage_change")
        self.assertEqual(session.run_batch.call_count, 2)

    def test_persistent_ceiling(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            for i in range(2):
                session = rest.Native(None, work, 0, 1)
                self.addCleanup(session.close)
                session.meter(work / "count.json", 1)
                with patch.object(rest.Native, "launch", return_value=rest.subprocess.CompletedProcess([], 0, "", "")) as run:
                    if i:
                        with self.assertRaisesRegex(RuntimeError, "verification"):
                            session.invoke(["create"])
                        run.assert_not_called()
                    else:
                        session.invoke(["create"])
                        run.assert_called_once()
