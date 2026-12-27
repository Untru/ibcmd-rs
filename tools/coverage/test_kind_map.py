"""Offline controls for kind_map. No XML or conversion process is needed."""
import json
from unittest import TestCase
from unittest.mock import patch

import kind_map as km


BUILD = km.BUILDS[0]


def manifest():
    return dict(evidence=dict(platform_version=BUILD, source_version="2.20", status="platform_proven"),
                variants=[
                    variant("configuration", "Configuration.xml", "Languages/A.xml", "Languages/B.xml"),
                    variant("Reports/R", "Reports/R.xml", "Reports/R/Forms/F.xml"),
                    variant("Subsystems/S", "Subsystems/S.xml", "Subsystems/S/Subsystems/N.xml"),
                ])


def variant(name, *paths):
    return dict(name=name, status="platform_proven", files=[dict(path=p, sha256="a" * 64) for p in paths])


def rows(source, equal):
    result = km.profile(BUILD, km.inventory(), source, {"equal": equal})
    return {r["owner"]: r for r in result["cases"]}


class KindMapTests(TestCase):
    def test_b2_read_counts_keep_unmeasured_kinds_separate(self):
        result = km.profile(BUILD, km.inventory(), manifest(), {"equal": ["Reports/R"]})
        self.assertEqual(result["totals"]["all"]["read"],
                         {"total": 49, "not_run": 1, "no_reference": 48})
        self.assertEqual(result["totals"]["Report"]["read"], {"total": 1, "not_run": 1})
        self.assertEqual(result["summary"]["with_reference"], 1)
        self.assertTrue(all(row["field"] is None for row in result["cases"]))

    def test_generator_observations_keep_their_build(self):
        obs = dict(authoritative=True, source={"platform_version": "bin"})
        self.assertEqual(km.source_group(obs), ("positive_unknown", None))
        obs["source"]["platform_version"] = BUILD
        self.assertEqual(km.source_group(obs), ("positive_versioned", BUILD))
        obs["authoritative"] = False
        self.assertEqual(km.source_group(obs), ("incomplete_versioned", BUILD))
        obs["refused"] = "missing recorder"
        self.assertEqual(km.source_group(obs), ("refused", BUILD))
        self.assertEqual(km.source_group(dict(authoritative=False, source="matrix")),
                         ("incomplete_unknown", None))

    def test_unversioned_source_does_not_inherit_the_example_build(self):
        source = manifest()
        source["variants"].append(variant("Enums/E", "Enums/E.xml"))
        enum = rows(source, ["Enums/E"])["Enum"]
        self.assertEqual(enum["group"], "positive_unknown")
        self.assertIsNone(enum["source_build"])
        self.assertEqual(enum["result"], "not_run")
        self.assertIsNone(enum["observed"])

    def test_only_direct_roots_count_and_missing_kinds_remain(self):
        result = rows(manifest(), ["configuration", "Subsystems/S"])
        self.assertEqual(len(result), 49)
        self.assertEqual(result["Configuration"]["requested_file"], "Configuration.xml")
        self.assertEqual(result["Language"]["examples"], 2)
        self.assertEqual(result["Language"]["variant"], "configuration")
        self.assertEqual(result["Subsystem"]["examples"], 1)
        self.assertEqual(result["Report"]["result"], "no_reference")
        self.assertIsNone(result["Report"]["reference"])
        self.assertEqual(result["AccountingRegister"]["group"], "refused")

    def test_wrong_profile_and_unproven_variants_refuse(self):
        source = manifest()
        source["evidence"]["source_version"] = "2.21"
        with self.assertRaisesRegex(ValueError, "unproven reference"):
            rows(source, [])
        source = manifest()
        source["variants"][1]["status"] = "unverified"
        with self.assertRaisesRegex(ValueError, "baseline"):
            rows(source, ["Reports/R"])

    def test_duplicate_variants_paths_and_baseline_entries_refuse(self):
        for duplicate in [variant("configuration"), variant("other", "Reports/R.xml")]:
            source = manifest()
            source["variants"].append(duplicate)
            with self.assertRaisesRegex(ValueError, "duplicate"):
                rows(source, [])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            rows(manifest(), ["configuration", "configuration"])

    def test_report_distinguishes_pinned_and_verified_xdto(self):
        inputs = [b"revision", b"fixtures", json.dumps(manifest()).encode(), b'{"equal":[]}']
        with patch.object(km, "BUILDS", [BUILD]), patch.object(km, "git", side_effect=inputs * 3), \
                patch.object(km, "verify_source") as verify:
            default = km.report("corpus")
            verify.assert_not_called()
            checked = km.report("corpus", xdto="generator")
            verify.assert_called_once_with("generator", checked["inventory"])
            verify.side_effect = ValueError("invalid classification")
            with self.assertRaisesRegex(ValueError, "invalid classification"):
                km.report("corpus", xdto="generator")
        self.assertEqual(default["xdto"], km.XDTO)
        self.assertEqual(checked["xdto"], default["xdto"])
        self.assertIs(default["xdto_verified"], False)
        self.assertIs(checked["xdto_verified"], True)

    def test_optional_checkout_must_match_the_pinned_table(self):
        with patch.object(km, "git", return_value=b""):
            with self.assertRaisesRegex(ValueError, "kind inventory"):
                km.verify_source("generator", km.inventory())

    def test_pinned_observations_match_by_name_blob_and_build(self):
        row = next(r for r in km.inventory() if r["owner"] == "Enum")
        entry = f"100644 blob {row['blob']}\tEnum.json\n".encode()
        raw = b'{"kind":"Enum","collection":"Enums","authoritative":true,"source":{"platform_version":"bin"}}'
        with patch.object(km, "git", side_effect=[entry, raw]):
            km.verify_source("generator", [row])
        with patch.object(km, "git", side_effect=[entry, raw.replace(b"bin", BUILD.encode())]):
            with self.assertRaisesRegex(ValueError, "classification"):
                km.verify_source("generator", [row])

    def test_read_baseline_does_not_verify_link_edits(self):
        source = manifest()
        source["variants"].append(variant("AccountingRegisters/CovTemplate_Bk",
                                          "AccountingRegisters/CovTemplate_Bk.xml"))
        result = rows(source, ["Reports/R", "AccountingRegisters/CovTemplate_Bk"])
        for name in ("Report", "AccountingRegister"):
            self.assertEqual(result[name]["result"], "not_run")
            self.assertIn("change", result[name]["missing_witnesses"])
