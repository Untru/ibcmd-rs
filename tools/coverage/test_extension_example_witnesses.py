"""Verify the historical 8.3.27 extension evidence for #577 outside the two-round corpus."""
import csv
from hashlib import sha256
import json
from unicodedata import normalize
import unittest

import edt_matrix as matrix
from edt_applicability import measured_examples


# Bind the original input.cfe to its platform XML bytes. The adopted cases
# contain selected objects, not full trees. ConfigDumpInfo is database-only.
CASES = {
    "adopted/props_all": "800c91d6ee19318a99fe9117eddaf4817c391b0bf51a561d97c6bcd66021863e",
    "adopted/document_children": "eca62c864e323c351f6aa32dca08ef1e6c07b23dc1433decff6132f79c46a824",
    "adopted/kinds": "6ef725dd299be8acd3680c27f4bf3f23ee7f3f802a2968f738ccc8819ef9e2f0",
    "extension_roots/values": "fff35e8c79f89960fd7954e5a540d9cf9df82351ee68b4fab033790af57f31b2",
    "extension_roots/spellings": "f9d8fe0024fda1014e5937e4351c3716eecadd7a8e0f48bd11d7c37e473bcadb",
}


class ExtensionExampleWitnesses(unittest.TestCase):
    def test_historical_cfe_and_platform_xml(self):
        for case, expected in CASES.items():
            with self.subTest(case=case):
                folder = matrix.ROOT / "tests/fixtures/external" / case
                files = [folder / "input.cfe"]
                files.extend(path for path in folder.rglob("*.xml") if path.name != "ConfigDumpInfo.xml")
                digest = sha256()
                for path in sorted(files, key=lambda p: normalize("NFC", p.as_posix())):
                    name = normalize("NFC", path.relative_to(folder).as_posix())
                    digest.update(name.encode() + b"\0" + sha256(path.read_bytes()).digest())
                self.assertEqual(digest.hexdigest(), expected)

    def test_each_historical_key_keeps_its_source_and_ownership(self):
        build = "8.3.27.2214"
        edition = matrix.BUILDS[build]
        registry = [json.loads(line) for line in matrix.REGISTRY.read_text(encoding="utf-8").splitlines()]
        index, _ = matrix.model(registry, build, edition)
        examples = measured_examples(build + "/extension", index, edition)
        report = matrix.ROOT / "docs/evidence/coverage-gaps-577-edt.csv"
        with report.open(encoding="utf-8", newline="") as stream:
            rows = [r for r in csv.DictReader(stream) if r["action"] == "add_example"]
        self.assertEqual(len(rows), 43)
        self.assertEqual(len({row["key"] for row in rows}), 43)
        xml_keys = set()
        for row in rows:
            key, source = row["key"], row["evidence"]
            with self.subTest(key=key):
                self.assertEqual((row["build"], row["scope"]), (build, "extension"))
                self.assertEqual(normalize("NFC", examples[key]["source"]), source)
                roles = {} if row["role"] == "unattributed" else {row["role"]: source}
                self.assertEqual({k: normalize("NFC", v) for k, v in examples[key]["roles"].items()}, roles)
                if key == "InformationRegister.Dimension.indexing=Index":
                    self.assertEqual(source, "openspec/changes/add-extension-dimension-index/evidence/keys.md")
                    self.assertTrue((matrix.ROOT / source).is_file())
                    continue
                self.assertTrue(source.endswith(".xml"))
                self.assertTrue(any(source.startswith(f"tests/fixtures/external/{case}/") for case in CASES))
                xml_keys.add(key)
        self.assertEqual(len(xml_keys), 42)
