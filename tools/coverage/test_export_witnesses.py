"""Keep the 2026-10-25 synthetic CF export observations in the equality gate.

Check the current pinned oracle for every historical path. The Rust test
coverage_sets_hold_their_baseline runs the exporter and compares its bytes.
"""
from collections import Counter
from hashlib import sha256
import unittest

from fixture_paths import ROOT, fixture_root, load


class ExportWitnesses(unittest.TestCase):
    def test_observed_variants_also_require_byte_equality(self):
        # The diagnostic classifier deliberately accepts a known symptom.
        # The full export gate must still reject a return of that symptom.
        ledger = load(ROOT / "tests/fixtures/coverage-records/observed-problems.json")
        by_set = {}
        for case in ledger["cases"]:
            by_set.setdefault(case["set"], set()).add(case["variant"])
        for name, variants in by_set.items():
            with self.subTest(corpus=name):
                baseline = load(ROOT / "tests/fixtures/coverage" / name / "baseline.json")
                self.assertEqual(variants - set(baseline["equal"]), set())

    def test_historical_paths_have_a_proven_owner_in_the_export_baseline(self):
        matrix = load(ROOT / "docs/evidence/coverage-corpus-matrix.json")
        observations = Counter()
        seen = set()
        for case in matrix["sets"]:
            if not case["export_differences"]:
                continue
            name = case["set"]
            corpus = fixture_root() / "coverage" / name
            manifest = load(corpus / "manifest.json")
            self.assertEqual(manifest["evidence"]["status"], "platform_proven", name)
            self.assertEqual(manifest["evidence"]["platform_version"], name.split("/")[0], name)
            equal = load(ROOT / "tests/fixtures/coverage" / name / "baseline.json")["equal"]
            for diff in case["export_differences"]:
                path = diff["path"]
                observations[diff["status"], case["cf_export_exit_code"]] += 1
                with self.subTest(corpus=name, path=path):
                    self.assertNotIn((name, path), seen)
                    seen.add((name, path))
                    owners = [
                        (variant["name"], file["sha256"])
                        for variant in manifest["variants"] if variant["status"] == "platform_proven"
                        for file in variant["files"] if file["path"] == path
                    ]
                    self.assertEqual(len(owners), 1, "expected exactly one platform-proven owner")
                    variant, digest = owners[0]
                    native = (corpus / "native" / path).read_bytes()
                    self.assertEqual(sha256(native).hexdigest(), digest)
                    self.assertIn(variant, equal)

        # An absent file after a refusal is an observation, not a separate defect.
        self.assertEqual(observations, {
            ("different", 0): 88, ("different", 2): 91,
            ("missing", 0): 11, ("missing", 2): 63,
        })


if __name__ == "__main__":
    unittest.main()
