"""Compare the two-module #793 model fixture across three Designer XML exports."""

import argparse
import hashlib
import json
from pathlib import Path
import re
from xml.etree import ElementTree


MODULES = {
    "OrderLabels": ("OrderMessages", "OrderCaption"),
    "ShipmentLabels": ("ShipmentMessages", "ShipmentCaption"),
}
EDGE = ("ShipmentMessages.ShipmentCaption", "OrderMessages.OrderCaption")


def local_name(element):
    return element.tag.rsplit("}", 1)[-1]


def child(element, name):
    return next(node for node in element if local_name(node) == name)


def configuration(root):
    return child(ElementTree.parse(root / "Configuration.xml").getroot(), "Configuration")


def module_descriptor(root, name):
    path = root / "CommonModules" / f"{name}.xml"
    descriptor = child(ElementTree.parse(path).getroot(), "CommonModule")
    assert child(child(descriptor, "Properties"), "Name").text == name
    return descriptor


def exported_methods(module):
    return re.findall(r"^[ \t]*Function (\w+)\(\) Export[ \t]*$", module, re.MULTILINE)


def returned_calls(module):
    return re.findall(r"^[ \t]*Return (\w+\.\w+)\(\);[ \t]*$", module, re.MULTILINE)


def variants(module):
    literal = re.search(r'NStr\("([^"]*)"\)', module).group(1)
    literal = re.sub(r"\n[ \t]*\|", "", literal)
    return dict(re.findall(r"\b(\w+)\s*=\s*'([^']*)'", literal))


def model(root, original_ids):
    config = configuration(root)
    properties = child(config, "Properties")
    script = child(properties, "ScriptVariant").text
    language = child(properties, "DefaultLanguage").text
    assert (script, language) == ("English", "Language.English"), root

    registered = sorted(
        element.text
        for element in child(config, "ChildObjects")
        if local_name(element) == "CommonModule"
    )
    expected = sorted(name for name, _ in MODULES.values())
    assert registered == expected, (root, registered)

    symbols = {}
    edges = []
    for original, (name, method) in MODULES.items():
        uuid = module_descriptor(root, name).attrib["uuid"]
        assert uuid == original_ids[original], (root, name)
        source = (root / "CommonModules" / name / "Ext/Module.bsl").read_text(encoding="utf-8-sig")
        assert exported_methods(source) == [method], (root, name)
        symbol = f"{name}.{method}"
        symbols[symbol] = uuid
        edges.extend((symbol, target) for target in returned_calls(source))
        if original == "OrderLabels":
            strings = variants(source)
            assert strings == {"en": "Order %1", "ru": "Заказ %1"}, (root, strings)

    assert edges == [EDGE], (root, edges)
    return {"script_variant": script, "default_language": language,
            "symbols": symbols, "edges": edges, "nstr": strings}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("original", type=Path, help="original Designer XML shared by the fixture")
    parser.add_argument("language_tool", type=Path, help="Designer export from synchronized EDT")
    parser.add_argument("designer_roundtrip", type=Path, help="native export from the Designer-built Rust CF")
    parser.add_argument("edt_roundtrip", type=Path, help="native export from the EDT-built Rust CF")
    args = parser.parse_args()

    original_ids = {
        name: module_descriptor(args.original, name).attrib["uuid"]
        for name in MODULES
    }
    reference = model(args.language_tool, original_ids)
    assert reference == model(args.designer_roundtrip, original_ids)
    assert reference == model(args.edt_roundtrip, original_ids)
    encoded = json.dumps(reference, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode("ascii")
    print("Model parity: 2 module identities, 2 exported methods, 1 call edge, 2 NStr variants")
    print(f"Semantic SHA-256: {hashlib.sha256(encoded).hexdigest()}")


if __name__ == "__main__":
    main()
