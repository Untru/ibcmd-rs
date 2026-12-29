"""Run with BINARY and the directory of the four synthetic samples from #1453."""
import argparse
from collections import Counter
import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET


FORM = "{http://v8.1c.ru/8.3/xcf/logform}"
ABS = "{http://v8.1c.ru/8.3/xcf/readable}Abs"
SAMPLES = {
    "baseline.cf": "ba0c6c794e8f478f40af5c2298b4f4765d9f4f0e677ad54d850289ed1953e7a7",
    "picture-v2.cf": "351e50b27ac31b1465b11def0a0afc7ab1efd29ac344f97bd6ab212289e3d80e",
    "baseline.cfe": "7c2b557f3bc964816aaca531ce1dbb4b0cdb21780c83c0c105680e07fcf5dda4",
    "picture-v2.cfe": "83b1102dd15abe801a38303ea7d09328d1e418710a8d0576543fd0b8e84cb020",
}
# Independent Designer 8.3.27.2342 exports documented in #1453.
EXPECTED = {
    ".cf": ("Catalogs/Samples/Forms/Card/Ext/Form.xml", ["Badge"], 74,
            "4837f208db5ad7a2f62c9090cf682499e6c3f2340096bc22ad79796624d56ab4"),
    ".cfe": ("DataProcessors/Demo/Forms/Card/Ext/Form.xml", ["ПанельВвода", "ПанельВывода"], 831,
             "ea86a554e374351e2f9baf1ff4d1d5c3dbb513edae3c245b94f3365c49cc3977"),
}


class PictureExport(unittest.TestCase):
    def test_complete_referenced_pngs(self):
        for name, digest in SAMPLES.items():
            with self.subTest(sample=name), tempfile.TemporaryDirectory() as tmp:
                source = args.samples / name
                self.assertEqual(hashlib.sha256(source.read_bytes()).hexdigest(), digest)
                output = Path(tmp) / "tree"
                subprocess.run([args.binary, "--telemetry", "cf", "export", source, output,
                                "--platform", "8.3.27"], check=True, stdout=subprocess.DEVNULL)
                path, items, size, sha = EXPECTED[source.suffix]
                form = output / path
                root = ET.parse(form).getroot()
                refs = [(item.attrib["name"], link.text)
                        for item in root.iter(FORM + "PictureDecoration")
                        for link in item.findall(f"{FORM}Picture/{ABS}")]
                self.assertCountEqual(refs, [(item, "Picture.png") for item in items])
                self.assertEqual(Counter(link.text for link in root.iter(ABS)),
                                 Counter(link for _, link in refs))
                for item, link in refs:
                    with self.subTest(item=item):
                        image = form.with_suffix("") / "Items" / item / link
                        self.assertTrue(image.is_file(), str(image.relative_to(output)))
                        data = image.read_bytes()
                        self.assertEqual(len(data), size)
                        self.assertEqual(hashlib.sha256(data).hexdigest(), sha)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("samples", type=Path)
    args = parser.parse_args()
    unittest.main(argv=[__file__])
