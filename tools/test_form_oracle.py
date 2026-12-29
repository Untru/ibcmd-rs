#!/usr/bin/env python3
"""Offline unit tests for clean-room `tools/form_oracle.py`."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import form_oracle as fo  # noqa: E402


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
