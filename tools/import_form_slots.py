"""Reduce the isolated contrasts to portable managed-form data.

Usage: python3 tools/import_form_slots.py /path/to/slotmap.csv [--build 8.5.1.1621]
Import in build order. Later files contain replacements and explicit null
removals relative to the previous sweep.

Keys are control and property XML tags. Paths are zero-based and relative to
the measured record (including its count cells). A bag_key selects a typed
entry at the count path. wire_mappings gives one code per path, in order.
Only explicit enumeration/boolean witnesses supply codes. A pair can locate
a structured property, but its example is never part of the schema.
"""

import argparse
import csv
import hashlib
import json
import re
from collections import defaultdict
from pathlib import Path

BUILDS = {
    "8.3.27.2214": ("2.20", 4241, 1446, None),
    "8.5.1.1621": ("2.21", 4777, 1581, "8.3.27.2214"),
    "8.5.4.2145": ("2.22", 4779, 1583, "8.5.1.1621"),
}


def output(build):
    return Path(__file__).resolve().parents[1] / "crates/ibcmd-schema/data" / f"form-oracle-slots-{build}.json"


def previous_properties(build):
    if build is None:
        return {}
    document = json.loads(output(build).read_text(encoding="utf-8"))
    if document["build"] != build or document.get("base") != BUILDS[build][3]:
        raise ValueError("inconsistent form slot base")
    properties = previous_properties(document.get("base"))
    for tag, entries in document["controls"].items():
        for name, spec in entries.items():
            if spec is None:
                del properties[tag, name]
            else:
                properties[tag, name] = spec
    return properties


def code(token, keyed):
    if keyed:
        # Keep only the scalar. The owning typed bag schema checks the type.
        entry = re.fullmatch(r'\{"(?:B"|N"|#",[0-9a-f-]{36}),(-?\d+)\}', token)
        if not entry:
            raise ValueError("unexpected bag value")
        token = entry[1]
    if not re.fullmatch(r"-?\d+", token):
        raise ValueError("expected a numeric code")
    return token


def property_spec(rows):
    coordinates, = {row["logical_paths"] for row in rows}
    if coordinates == "unresolved":
        raise ValueError("no measured coordinate")
    paths = []
    spec = {"slot_access": paths}
    for path in coordinates.split():
        match = re.fullmatch(r"((?:\[\d+\])+)(?:\.(\d+))?", path)
        if not match:
            raise ValueError("unknown path syntax")
        paths.append([int(i) for i in re.findall(r"\d+", match[1])])
        if match[2]:
            spec["bag_key"] = int(match[2])

    for row in rows:
        if row["level"] == "pair":
            base = json.loads(row["stored_base"])
            if re.fullmatch(r"-?\d+", row["xml_value"]):
                spec["number_probe"] = row["xml_value"]
            if (re.fullmatch(r"-?\d+", row["xml_value"])
                    and len(base) == 1 and re.fullmatch(r"-?\d+", base[0])
                    and row["logical_paths"] in json.loads(row["slot_path"])):
                spec["control_wire"] = base
            continue
        xml = row["xml_value"]
        if row["level"] != "value" or not re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*", xml):
            raise ValueError("unexpected enum witness")
        values = json.loads(row["logical_values"])
        if len(paths) != len(values):
            raise ValueError("wrong wire arity")
        if row["verdict"] == "default":
            spec["default_xml"] = xml
        if values == ["<inactive>"]:
            # Absence of the optional bag does not establish a child code.
            continue
        codes = [code(token, "bag_key" in spec) for token in values]
        spec.setdefault("wire_mappings", {})[xml] = codes
        if row["verdict"] == "default":
            spec["control_wire"] = codes
        elif row["verdict"] in ("changed", "lost"):
            native = row["native_value"]
            if native and not re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*", native):
                raise ValueError("unexpected replacement")
            spec.setdefault("replacement", {})[xml] = native or None
        elif row["verdict"] == "omitted, default not in the model":
            if row["native_value"] or row["whole_tree_equal"] != "1":
                raise ValueError("unverified omission")
            spec.setdefault("replacement", {})[xml] = None
    return spec


def generate(source, build="8.3.27.2214"):
    dialect, witnesses, count, base = BUILDS[build]
    grouped = defaultdict(list)
    with source.open(encoding="utf-8-sig", newline="") as stream:
        for row in csv.DictReader(stream, delimiter=";"):
            if row["pairing"] != "matched":
                continue
            key = row["element"], row["property"]
            if row["logical_paths"] == "unresolved":
                continue  # No isolated storage coordinate in this sweep.
            if not all(re.fullmatch(r"[A-Za-z][A-Za-z0-9]*", tag) for tag in key):
                raise ValueError("invalid XML tag")
            grouped[key].append(row)
    if sum(map(len, grouped.values())) != witnesses or len(grouped) != count:
        raise ValueError(f"expected the complete {build} sweep")
    previous = previous_properties(base)
    controls = defaultdict(list)
    for control, tag in sorted(grouped.keys() | previous.keys()):
        key = control, tag
        value = property_spec(grouped[key]) if key in grouped else None
        if value == previous.get(key):
            continue
        spec = json.dumps(value, separators=(",", ":"), sort_keys=True)
        controls[control].append(f'  "{tag}":{spec}')
    blocks = [f' "{tag}":{{\n' + ",\n".join(props) + "\n }" for tag, props in controls.items()]
    metadata = {
        "schemaVersion": 1,
        "source": {
            "product": "1C:Enterprise",
            "release": build,
            "derivation": f"Isolated synthetic XML {dialect} form contrasts against native storage and export",
            "inputSha256": hashlib.sha256(source.read_bytes()).hexdigest(),
        },
        "build": build,
    }
    if base:
        metadata["base"] = base
    header = json.dumps(metadata, separators=(",", ":"))
    return header[:-1] + ',"controls":{\n' + ",\n".join(blocks) + "\n}}\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--build", choices=BUILDS, default="8.3.27.2214")
    args = parser.parse_args()
    output(args.build).write_text(generate(args.source, args.build), encoding="utf-8", newline="\n")
