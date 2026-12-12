"""Inventory of XML witnesses, independent of conversion and database results."""
import argparse
import hashlib
import json
from pathlib import Path
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
REGISTRY = ROOT / "crates/ibcmd-edt/vendor/morph1c/models/version_registry.jsonl"
CORPUS = ROOT / "tests/fixtures/1c-fixtures/coverage"
SNAPSHOT = Path(__file__).with_name("edt-observations.json")
BUILDS = {"8.3.27.2214": "2.20", "8.5.1.1150": "2.21"}
MD = "http://v8.1c.ru/8.3/MDClasses"
FORM = "http://v8.1c.ru/8.3/xcf/logform"
CORE = "{http://v8.1c.ru/8.1/data/core}"


def version(value):
    return tuple(map(int, value.split(".")))


def model(rows, platform, edition):
    enums = {r["name"]: r for r in rows if r["record"] == "enum"}
    index, inventory = {}, set()
    for r in rows:
        if r["record"] != "property" or r["format"] != edition:
            continue
        key = r["key"]
        route = r["owner"], r["element"], r["designer"]
        if key in inventory or route in index:
            raise ValueError(f"duplicate registry entry {route}")
        inventory.add(key)
        enum = enums.get(r.get("enum"), {})
        literals = {value for value in enum.get("literals", [])
                    if version(enum.get("literals_with_since", {}).get(value, "0")) <= version(platform)}
        # Boolean candidates come from platform_dump samples, not a declaration of type.
        if "enum" not in r and r.get("values") and set(r["values"]) <= {"true", "false"}:
            literals = {"true", "false"}
        index[route] = key, literals
        inventory.update(f"{key}={v}" for v in literals)
    if not index:
        raise ValueError(f"missing edition {edition}")
    return index, inventory


READABLE = "{http://v8.1c.ru/8.3/xcf/readable}"
APP = "{http://v8.1c.ru/8.2/managed-application/core}"
EMBEDDED = {
    "{http://v8.1c.ru/8.2/roles}Rights",
    "{http://v8.1c.ru/8.3/xcf/extrnprops}CommandInterface",
    "{http://v8.1c.ru/8.3/xcf/extrnprops}ExtPicture",
    "{http://v8.1c.ru/8.2/data/spreadsheet}document",
    "{http://v8.1c.ru/8.1/data-composition-system/schema}DataCompositionSchema",
}
DCS = {f"{{http://v8.1c.ru/8.1/data-composition-system/{part}}}"
       for part in ("settings", "core", "schema", "area-template")}


def properties_in(root, index, edition):
    """Yield only direct model edges, retaining the node for controlled mutations."""
    embedded = root.tag in EMBEDDED
    if root.get("version", edition if embedded else None) != edition:
        return
    if root.tag == f"{{{MD}}}MetaDataObject" and len(root) == 1 and root[0].tag.startswith(f"{{{MD}}}"):
        prefix = f"{{{MD}}}"
        owner = root[0].tag[len(prefix):]
    elif embedded or root.tag == f"{{{FORM}}}Form":
        uri, owner = root.tag.split("}")
        prefix = uri + "}"
    else:
        return
    direct = DCS if owner == "DataCompositionSchema" else {prefix}
    for node in root.iter():
        uri, _, element = node.tag.partition("}")
        ns = uri + "}"
        if ns == CORE or (ns == APP and owner == "Configuration" and element == "functionality"):
            children, allowed = node, {ns}
        elif ns in direct:
            if (owner, element) in {("ExtPicture", "Picture"), ("CommandInterface", "Visibility")}:
                children, allowed = node, {READABLE}
            elif (owner, element) in {("document", "line"), ("StyleItem", "Value")}:
                children, allowed = node, {"{http://v8.1c.ru/8.1/data/ui}"}
            elif element == "valueType" and owner == "DataCompositionSchema":
                children, allowed = node, {CORE}
            elif element in ("Type", "UsePurposes", "Source"):
                children, allowed = node, {CORE}
            elif element in ("InputByString", "RegisterRecords", "Content", "RegisteredDocuments", "Use", "Documents"):
                children, allowed = node, {READABLE}
            elif embedded or owner == "Form":
                children, allowed = node, direct
            else:
                children, allowed = node.find(prefix + "Properties"), {prefix}
        else:
            continue
        if children is None:
            continue
        for child in children:
            uri, _, field = child.tag.partition("}")
            if uri + "}" not in allowed:
                continue
            match = index.get((owner, element, field))
            if match:
                yield match[0], match[1], child


def observe(root, index, edition):
    seen = set()
    for key, literals, child in properties_in(root, index, edition):
        seen.add(key)
        if child.text in literals and len(child) == 0:
            seen.add(f"{key}={child.text}")
    return seen


def regressions(expected, current):
    errors = []
    if expected["model"] != current["model"]:
        errors.append("model inventory changed, review editions and enum domains")
    for name, previous in expected["cases"].items():
        missing = sorted(set(previous) - set(current["cases"].get(name, [])))
        if missing:
            errors.append(f"{name} lost {len(missing)} witnesses: {missing[:10]}")
    return errors


def scan():
    rows = [json.loads(line) for line in REGISTRY.read_text(encoding="utf-8").splitlines()]
    digest = hashlib.sha256()
    cases, report = {}, {}
    for platform, edition in BUILDS.items():
        index, inventory = model(rows, platform, edition)
        properties = {r["key"]: r for r in rows if r.get("format") == edition and r["record"] == "property"}
        derived = {k for k, r in properties.items() if r.get("edt_source")}
        flags = {f"{key}={value}" for key, values in index.values()
                 if "enum" not in properties[key] for value in values}
        routes = [(list(route), key, sorted(values), properties[key].get("enum"), properties[key].get("edt_source"))
                  for route, (key, values) in sorted(index.items())]
        digest.update(json.dumps([platform, edition, routes]).encode())
        unresolved = sorted(r["key"] for r in rows if r.get("format") == edition
                            and "enum" in r and r["record"] == "property"
                            and not index[r["owner"], r["element"], r["designer"]][1])
        for kind, pattern in [("configuration", "*/native"), ("extension", "extensions/*/native")]:
            name = f"{platform}/{kind}"
            seen = set()
            for folder in (CORPUS / platform).glob(pattern):
                for path in folder.rglob("*.xml"):
                    root = ET.parse(path).getroot()
                    seen.update(observe(root, index, edition))
            if not seen:
                raise ValueError(f"no XML witnesses for {name}")
            cases[name] = sorted(seen)
            used = len(seen & properties.keys())
            counts = {"properties": [used, len(index)],
                      "with_edt_source": [len(seen & derived), len(derived)],
                      "enum_values": [len(seen - flags) - used, len(inventory - flags) - len(index)],
                      "boolean_candidates": [len(seen & flags), len(flags)]}
            print(name, counts, flush=True)
            report[name] = dict(edition=edition, **counts, unresolved_domains=unresolved,
                                missing=sorted(inventory - seen))
    return {"model": digest.hexdigest(), "cases": cases}, report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write-snapshot", action="store_true")
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    snapshot, details = scan()
    if args.report:
        args.report.parent.mkdir(exist_ok=True, parents=True)
        args.report.write_text(json.dumps({"model": snapshot["model"], "xml_only": details},
                                          indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    if args.write_snapshot:
        SNAPSHOT.write_text(json.dumps(snapshot, indent=2, ensure_ascii=False) + "\n",
                            encoding="utf-8", newline="\n")
    else:
        failures = regressions(json.loads(SNAPSHOT.read_text(encoding="utf-8")), snapshot)
        if failures:
            raise SystemExit("\n".join(failures))
