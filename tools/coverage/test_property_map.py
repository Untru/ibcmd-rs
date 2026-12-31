"""Offline corruption controls for the property inventory."""
from copy import deepcopy
import tempfile
from pathlib import Path
from unittest import TestCase
from unittest.mock import patch
import property_map as pm


class ControlTests(TestCase):
    @classmethod
    def setUpClass(cls):
        cls.inventory = pm.inventory()
        cls.build = pm.pilot.BUILDS[0]
        cls.fields = pm.controls(cls.build, cls.inventory)

    def test_missing_field(self):
        broken = self.fields.copy()
        del broken["Catalog", "EditType"]
        with self.assertRaisesRegex(ValueError, "EditType"):
            pm.check_fields(self.inventory, broken)

    def test_explicit_zero_cannot_be_substituted(self):
        broken = deepcopy(self.fields)
        values = broken["Catalog", "CodeLength"]
        values[pm.pilot.ZERO]["value"] = "9"
        with self.assertRaisesRegex(ValueError, "CodeLength"):
            pm.check_zeros(self.build, broken)

    def test_unique_keys(self):
        rows = list(self.inventory.values())
        with self.assertRaisesRegex(ValueError, "duplicate"):
            pm.index_inventory(rows + rows[:1])

    def test_pilot_and_extra_fields_have_one_edit_each_way(self):
        for build in pm.pilot.BUILDS:
            fields = pm.controls(build, self.inventory)
            for key, values in fields.items():
                cases = list(pm.edit_cases(self.inventory[key], values))
                self.assertEqual(len(cases), 2)
                self.assertEqual({case.new is None for _, case in cases}, {True, False})
                for path, case in cases:
                    self.assertEqual(values[path]["value"], case.old)
                    self.assertNotEqual(case.old, case.new)

    def test_owner_edit_leaves_child_intact(self):
        data = (b"<Properties>\r\n\t<Flag>true</Flag>\r\n</Properties>\r\n"
                b"<Properties>\r\n\t<Flag>true</Flag>\r\n</Properties>")
        self.assertEqual(pm.change_owner(data, "Flag", "true", "false"),
                         data.replace(b"true", b"false", 1))

    def test_two_edits_do_not_replace_missing_owner(self):
        cases = []
        for new in ("true", None):
            cases.extend([dict(owner="A", field="Flag", operation="saved_cf",
                               new=new, result="exact", independent="missing")] * 2)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            pm.summarize({("A", "Flag"): {}, ("B", "Flag"): {}}, cases)

    def test_native_selection_is_independent_of_control_file(self):
        for build in pm.pilot.BUILDS:
            selected = pm.isolated_fields(pm.pilot.combined(build) / "native")
            self.assertEqual(self.inventory.keys(), selected.keys())

    def test_expanded_controls_are_reproducible_across_orderings(self):
        reversed_index = dict(reversed(self.inventory.items()))
        reordered = pm.controls(self.build, reversed_index)
        self.assertEqual(self.fields, reordered)

    def test_nested_subsystems_are_read_but_not_used_as_edit_probes(self):
        nested = {
            "Subsystems/CovNetworkSubsystem/Subsystems/CovDeepChild.xml",
            "Subsystems/CovNetworkSubsystem/Subsystems/CovDeepChild/Subsystems/CovDeepLeaf.xml",
            "Subsystems/CovRightsTree/Subsystems/CovChildA.xml",
            "Subsystems/CovRightsTree/Subsystems/CovChildB.xml",
        }
        for build, total in zip(pm.pilot.BUILDS, (4973, 4652, 5222), strict=True):
            fields = pm.controls(build, self.inventory)
            self.assertEqual(sum(map(len, fields.values())), total)
            for name in ("UseOneCommand", "IncludeHelpInContents", "IncludeInCommandInterface"):
                key = ("Subsystem", name)
                values = fields[key]
                with self.subTest(build=build, field=name):
                    self.assertEqual({p for p in values if p.count("/") > 1}, nested)
                    self.assertEqual(len({values[p]["uuid"] for p in nested}), 4)
                    edits = list(pm.edit_cases(self.inventory[key], values))
                    self.assertEqual([path for path, _ in edits], ["Subsystems/CovTemplate.xml"] * 2)

    def test_missing_nested_subsystem_stops_the_inventory(self):
        glob = Path.glob

        def without_leaf(folder, pattern):
            return (p for p in glob(folder, pattern) if p.name != "CovDeepLeaf.xml")

        with patch.object(Path, "glob", without_leaf), self.assertRaisesRegex(ValueError, "CovDeepLeaf.xml"):
            pm.controls(self.build, self.inventory)

    def test_refusals_and_unknown_truth_are_not_verified(self):
        case = dict(owner="Catalog", field="CodeLength", operation="saved_cf",
                    independent="missing operation-specific reference")
        cases = [dict(case, new="11", result="exact"), dict(case, new=None, result="refused")]
        totals = pm.summarize({("Catalog", "CodeLength"): {}}, cases)
        self.assertEqual(totals["pilot"]["change"]["verified"], 0)
        self.assertEqual(totals["Catalog"]["omit"]["refused"], 1)
        self.assertEqual(totals["Catalog"]["change"]["no_reference"], 1)

    def test_summary_requires_all_native_read_paths(self):
        key = ("Catalog", "EditType")
        fields = {key: {"a.xml": {}, "b.xml": {}}}
        base = dict(owner=key[0], field=key[1], result="exact")
        cases = [dict(base, operation="saved_cf", new=v) for v in ("InList", None)]
        for paths in ([], ["a.xml"], ["a.xml", "foreign.xml"]):
            with self.subTest(paths=paths), self.assertRaisesRegex(ValueError, "EditType"):
                pm.summarize(fields, cases + [dict(base, operation="read", requested_file=p)
                                              for p in paths])

    def test_export_refuses_duplicate_or_nested_scalar(self):
        key = ("Catalog", "Flag")
        template = "Catalogs/CovTemplate.xml"
        index = {key: dict(folder="Catalogs", field_id="Flag")}
        fields = {key: {template: dict(uuid="id", present=True, value="true")}}
        records = {"id": dict(fields={"Flag": dict(id="Flag", value="true")}, revision="57")}
        with tempfile.TemporaryDirectory() as root:
            work = Path(root)
            output = work / "src" / template
            output.parent.mkdir(parents=True)
            for tag in ("<Flag>true</Flag><Flag>false</Flag>", "<Flag>true<X/></Flag>"):
                output.write_text('<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses">'
                                  f'<Catalog uuid="id"><Properties>{tag}</Properties></Catalog></MetaDataObject>')
                with self.subTest(tag=tag), self.assertRaisesRegex(ValueError, "Flag"):
                    pm.read_rows(work, index, fields, records)

    def test_loss_of_one_named_variant_cannot_switch_the_transition(self):
        lost = "CovChoiceMode_FromForm.xml"
        glob = Path.glob

        def without_variant(folder, pattern):
            return (p for p in glob(folder, pattern) if p.name != lost)

        with patch.object(Path, "glob", without_variant):
            for build in pm.pilot.BUILDS:
                with self.subTest(build=build), self.assertRaisesRegex(ValueError, lost):
                    pm.controls(build, self.inventory)

    def test_metadata_namespaces_are_part_of_the_observation(self):
        template = pm.pilot.combined(self.build) / "native/Catalogs/CovTemplate.xml"
        data = template.read_bytes()
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / template.name
            for element in (b"MetaDataObject", b"Catalog", b"Properties", b"CodeLength"):
                prefix = b"<" + element
                changed = (data.replace(b'xmlns="http://v8.1c.ru/8.3/MDClasses"', b'xmlns="urn:foreign"', 1)
                           if element == b"MetaDataObject" else
                           data.replace(prefix, prefix + b' xmlns="urn:foreign"', 1))
                self.assertNotEqual(data, changed)
                path.write_bytes(changed)
                with self.subTest(element=element), self.assertRaises(ValueError):
                    pm.observation(path, "Catalog", "CodeLength")

    def test_failed_read_is_distinct_from_nonpilot_skip(self):
        def export(binary, build, saved):
            (saved / "src").mkdir()
            (saved / "src" / "control.xml").write_bytes(b"<control/>")
            return "digest"

        for failed in [("Catalog", "CodeLength"), ("Catalog", "EditType")]:
            skipped = next(k for k in self.fields if k not in pm.PILOT and k != failed)
            fields = {k: self.fields[k] for k in (failed, skipped)}
            reads = [dict(owner=k[0], field=k[1], requested_file=p, operation="read",
                          result="changed" if k == failed else "exact", first_difference=k == failed)
                     for k, values in fields.items() for p in values]
            with (self.subTest(failed=failed), patch.object(pm, "controls", return_value=fields),
                  patch.object(pm.pilot, "export_saved", side_effect=export),
                  patch.object(pm, "stored"), patch.object(pm, "read_rows", return_value=reads),
                  patch.object(pm, "edit") as edit):
                report = pm.profile(None, None, self.build, self.inventory, "pilot")
                edit.assert_not_called()
                for op in ("change", "omit"):
                    counts = report["totals"]["all"][op]
                    self.assertEqual(counts["unsupported_read"], 1)
                    self.assertEqual(counts["unsupported"], 1)
                for key, result, reason in [(failed, "unsupported_read", "failed read control"),
                                             (skipped, "unsupported", "no pilot case")]:
                    edits = [(r["result"], r["independent"]) for r in report["cases"]
                             if r["operation"] == "saved_cf" and (r["owner"], r["field"]) == key]
                    self.assertEqual(edits, [(result, reason)] * 2)

    def test_missing_manifest_owner_prevents_report(self):
        lost = "CovBindingGoods.xml"
        glob = Path.glob

        def without_owner(folder, pattern):
            return (p for p in glob(folder, pattern) if p.name != lost)

        with tempfile.TemporaryDirectory() as root:
            report = Path(root) / "report.json"
            with (patch.object(Path, "glob", without_owner),
                  patch.object(pm.pilot, "BUILDS", ["8.5.1.1150"]),
                  patch.object(pm.pilot, "digest", return_value="digest"),
                  patch.object(pm.pilot, "check_identity"), patch.object(pm.pilot, "git"),
                  patch.object(pm.subprocess, "check_output", return_value="ibcmd-rs test"),
                  patch.object(pm.pilot, "export_saved", side_effect=AssertionError("started export")),
                  patch("sys.argv", ["map", "cli", "helper", str(report), "--sha256", "digest"]),
                  self.assertRaisesRegex(ValueError, lost)):
                pm.main()
            self.assertFalse(report.exists())

    def test_client_pilot_requires_server_on_the_same_module(self):
        module = "CommonModule"
        keys = [(module, "Server"), (module, pm.pilot.CLIENT), ("Catalog", "CheckUnique")]
        fields = {k: self.fields[k] for k in keys}
        records = {}
        for key, values in fields.items():
            for value in values.values():
                record = records.setdefault(value["uuid"], dict(revision="1", fields={}))
                record["fields"][key[1]] = dict(id=self.inventory[key]["field_id"], value=value["value"])

        def export(binary, build, saved):
            source = pm.pilot.combined(build) / "native"
            for path in {p for values in fields.values() for p in values}:
                dest = saved / "src" / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                data = (source / path).read_bytes()
                if path == corrupt:
                    old, new = (b"true", b"false") if path == pm.pilot.MODULE else (b"false", b"true")
                    data = pm.pilot.replace_once(data, b"<Server>" + old, b"<Server>" + new)
                dest.write_bytes(data)
            return "digest"

        for corrupt in (pm.pilot.MODULE, "CommonModules/CovTemplate.xml"):
            with (self.subTest(corrupt=corrupt), patch.object(pm, "controls", return_value=fields),
                  patch.object(pm.pilot, "export_saved", side_effect=export),
                  patch.object(pm, "stored", return_value=records),
                  patch.object(pm.pilot, "measure_cf", return_value="refusal") as measure):
                result = pm.profile(None, None, self.build, self.inventory, "pilot")
                edits = [r for r in result["cases"] if r["operation"] == "saved_cf"]
                blocked = corrupt == pm.pilot.MODULE
                expected = "unsupported_read" if blocked else "refused"
                self.assertEqual([r["result"] for r in edits if r["field"] == pm.pilot.CLIENT],
                                 [expected, expected])
                calls = [call.args[3].field for call in measure.call_args_list]
                self.assertEqual(calls.count(pm.pilot.CLIENT), 0 if blocked else 2)
                self.assertEqual(calls.count("CheckUnique"), 2)
