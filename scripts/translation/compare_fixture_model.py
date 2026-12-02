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
LINE_END = r"[ \t]*(?://[^\n]*)?\n"
GAP = rf"(?:{LINE_END})*[ \t]*"
NSTR = r'NStr[ \t]*\([ \t]*"(?P<literal>(?:[^"\n]|\n[ \t]*\|)*)"[ \t]*\)'
CALL = r"(?P<owner>\w+)[ \t]*\.[ \t]*(?P<member>\w+)[ \t]*\([ \t]*\)"


def local_name(element):
    return element.tag.rsplit("}", 1)[-1]


def child(element, name):
    children = [node for node in element if local_name(node) == name]
    if len(children) != 1:
        raise ValueError(f"{local_name(element)}: expected one {name}, got {len(children)}")
    return children[0]


def configuration(root):
    return child(ElementTree.parse(root / "Configuration.xml").getroot(), "Configuration")


def module_descriptor(root, name):
    path = root / "CommonModules" / f"{name}.xml"
    descriptor = child(ElementTree.parse(path).getroot(), "CommonModule")
    if child(child(descriptor, "Properties"), "Name").text != name:
        raise ValueError(f"{path}: expected module name {name}")
    return descriptor


def return_statement(source, method, expression):
    pattern = (
        rf"{GAP}Function[ \t]+{re.escape(method)}[ \t]*\([ \t]*\)[ \t]+Export{LINE_END}"
        rf"{GAP}Return[ \t]+{expression}[ \t]*;{LINE_END}"
        rf"{GAP}EndFunction{LINE_END}{GAP}"
    )
    match = re.fullmatch(pattern, source + "\n")
    if match is None:
        raise ValueError(f"{method}: expected exactly one function with the fixture's return statement")
    return match


def variants(literal):
    literal = re.sub(r"\n[ \t]*\|", "\n", literal)
    values = {}
    for clause in literal.split(";"):
        match = re.fullmatch(r"\s*(\w+)\s*=\s*'([^']*)'\s*", clause)
        if match is None:
            raise ValueError(f"invalid NStr variant {clause!r}")
        language, value = match.groups()
        if language in values:
            raise ValueError(f"duplicate NStr variant for {language!r}")
        values[language] = value
    return values


def model(root, original_ids):
    config = configuration(root)
    properties = child(config, "Properties")
    script = child(properties, "ScriptVariant").text
    language = child(properties, "DefaultLanguage").text
    if (script, language) != ("English", "Language.English"):
        raise ValueError(f"{root}: expected English script and default language, got {script}, {language}")

    registered = sorted(
        element.text
        for element in child(config, "ChildObjects")
        if local_name(element) == "CommonModule"
    )
    expected = sorted(name for name, _ in MODULES.values())
    if registered != expected:
        raise ValueError(f"{root}: unexpected registered modules {registered}")

    symbols = {}
    edges = []
    for original, (name, method) in MODULES.items():
        uuid = module_descriptor(root, name).attrib["uuid"]
        if uuid != original_ids[original]:
            raise ValueError(f"{root}: identity changed for {name}")
        source = (root / "CommonModules" / name / "Ext/Module.bsl").read_text(encoding="utf-8-sig")
        symbol = f"{name}.{method}"
        symbols[symbol] = uuid
        if original == "OrderLabels":
            statement = return_statement(source, method, NSTR)
            strings = variants(statement["literal"])
            if strings != {"en": "Order %1", "ru": "Заказ %1"}:
                raise ValueError(f"{root}: unexpected NStr variants {strings}")
        else:
            statement = return_statement(source, method, CALL)
            edges.append((symbol, f'{statement["owner"]}.{statement["member"]}'))

    if edges != [EDGE]:
        raise ValueError(f"{root}: unexpected call edges {edges}")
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
    for roundtrip in (args.designer_roundtrip, args.edt_roundtrip):
        if reference != model(roundtrip, original_ids):
            raise ValueError(f"{roundtrip}: model differs from Language Tool")
    encoded = json.dumps(reference, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode("ascii")
    print("Model parity: 2 module identities, 2 exported methods, 1 call edge, 2 NStr variants")
    print(f"Semantic SHA-256: {hashlib.sha256(encoded).hexdigest()}")


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        raise SystemExit(str(error)) from error
