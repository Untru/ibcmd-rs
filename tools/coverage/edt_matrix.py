"""Inventory of XML witnesses, independent of conversion and database results."""
import argparse
import sys
import hashlib
import json
from pathlib import Path
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
REGISTRY = ROOT / "crates/ibcmd-edt/vendor/morph1c/models/version_registry.jsonl"
CORPUS = ROOT / "tests/fixtures/1c-fixtures/coverage"
SNAPSHOT = Path(__file__).with_name("edt-observations.json")
sys.path.insert(0, str(CORPUS.parent / "tools/coverage"))
from trial_model import BUILDS, FORM, MD, observe, projection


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


PROBE_VALUES = {"Left", "Right", "Center", "Top", "Bottom", "Auto", "OnActivate",
                                "Enable", "Disable", "Vertical", "Horizontal", "Compact", "Usual",
                                "Interval", "Multiple", "Single", "None", "Picture", "PictureAndText",
                                "Always", "Broken", "BrokenTilt", "Items", "Folders", "FoldersAndItems",
                                "ShowInDropList", "ShowInDropListAndInInputField", "ShowInInputField"}


def project_domains(rows, build):
    index, _ = model(rows, build, BUILDS[build])
    by_key = {r["key"]: r for r in rows
              if r["record"] == "property" and r["format"] == BUILDS[build]}
    records = []
    for route, (key, values) in sorted(index.items()):
        extras = []
        if not values and route[0] == "Form":
            extras = sorted(PROBE_VALUES.intersection(by_key[key].get("values", {})))
        records.append([*route, key, sorted(values), extras])
    return records


def check_domains(rows, build):
    if projection(build) != project_domains(rows, build):
        raise ValueError(f"trial inputs out of date for {build}, regenerate domains.json")


def write_domains(rows, path):
    groups = []
    for build in BUILDS:
        records = [json.dumps(record, ensure_ascii=False) for record in project_domains(rows, build)]
        groups.append(f'  "{build}": [\n    ' + ",\n    ".join(records) + "\n  ]")
    path.write_text("{\n" + ",\n".join(groups) + "\n}\n", encoding="utf-8", newline="\n")


def regressions(expected, current):
    errors = []
    if expected["model"] != current["model"]:
        errors.append("model inventory changed, review editions and enum domains")
    for name, previous in expected["cases"].items():
        missing = sorted(set(previous) - set(current["cases"].get(name, [])))
        if missing:
            errors.append(f"{name} lost {len(missing)} witnesses: {missing[:10]}")
    return errors


def counts(seen, index, inventory, properties):
    derived = {k for k, r in properties.items() if r.get("edt_source")}
    flags = {f"{key}={value}" for key, values in index.values()
             if "enum" not in properties[key] for value in values}
    used = len(seen & properties.keys())
    return {"properties": [used, len(index)],
            "with_edt_source": [len(seen & derived), len(derived)],
            "enum_values": [len(seen - flags) - used, len(inventory - flags) - len(index)],
            "boolean_candidates": [len(seen & flags), len(flags)]}


def profile(rows, platform, edition, digest):
    index, inventory = model(rows, platform, edition)
    properties = {r["key"]: r for r in rows if r.get("format") == edition and r["record"] == "property"}
    routes = [(list(route), key, sorted(values), properties[key].get("enum"), properties[key].get("edt_source"))
              for route, (key, values) in sorted(index.items())]
    digest.update(json.dumps([platform, edition, routes]).encode())
    unresolved = sorted(r["key"] for r in rows if r.get("format") == edition
                        and "enum" in r and r["record"] == "property"
                        and not index[r["owner"], r["element"], r["designer"]][1])
    return index, inventory, properties, unresolved


def scan():
    rows = [json.loads(line) for line in REGISTRY.read_text(encoding="utf-8").splitlines()]
    digest = hashlib.sha256()
    cases, report = {}, {}
    for platform, edition in BUILDS.items():
        check_domains(rows, platform)
        index, inventory, properties, unresolved = profile(rows, platform, edition, digest)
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
            totals = counts(seen, index, inventory, properties)
            print(name, totals, flush=True)
            report[name] = dict(edition=edition, **totals, unresolved_domains=unresolved,
                                missing=sorted(inventory - seen))
    return {"model": digest.hexdigest(), "cases": cases}, report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write-snapshot", action="store_true")
    parser.add_argument("--report", type=Path)
    parser.add_argument("--export-domains", type=Path)
    args = parser.parse_args()
    if args.export_domains:
        write_domains([json.loads(line) for line in REGISTRY.read_text(encoding="utf-8").splitlines()],
                      args.export_domains)
        raise SystemExit(0)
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
