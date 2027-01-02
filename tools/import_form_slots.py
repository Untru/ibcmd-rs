"""Reduce the isolated 8.3.27.2214 contrasts to portable managed-form data.

Usage: python3 tools/import_form_slots.py /path/to/slotmap.csv

Keys are control and property XML tags. Paths are zero-based and relative to
the measured record (including its count cells). A bag_key selects a typed
entry at the count path. wire_mappings gives one code per path, in order.
Only explicit enumeration/boolean witnesses supply codes. A pair can locate
a structured property, but its example is never part of the schema.
"""

import csv
import hashlib
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

BUILD = "8.3.27.2214"
OUTPUT = Path(__file__).resolve().parents[1] / "crates/ibcmd-schema/data" / f"form-oracle-slots-{BUILD}.json"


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
    return spec


def generate(source):
    grouped = defaultdict(list)
    with source.open(encoding="utf-8-sig", newline="") as stream:
        for row in csv.DictReader(stream, delimiter=";"):
            if row["pairing"] != "matched":
                continue
            key = row["element"], row["property"]
            if key == ("InputField", "MultipleValuesPicture"):
                continue  # Neither picture changed the control.
            if not all(re.fullmatch(r"[A-Za-z][A-Za-z0-9]*", tag) for tag in key):
                raise ValueError("invalid XML tag")
            grouped[key].append(row)
    if sum(map(len, grouped.values())) != 4241:
        raise ValueError(f"expected the complete {BUILD} sweep")
    controls = defaultdict(list)
    for (control, tag), rows in sorted(grouped.items()):
        spec = json.dumps(property_spec(rows), separators=(",", ":"), sort_keys=True)
        controls[control].append(f'  "{tag}":{spec}')
    blocks = [f' "{tag}":{{\n' + ",\n".join(props) + "\n }" for tag, props in controls.items()]
    metadata = {
        "schemaVersion": 1,
        "source": {
            "product": "1C:Enterprise",
            "release": BUILD,
            "derivation": "Isolated synthetic XML 2.20 form contrasts against native storage and export",
            "inputSha256": hashlib.sha256(source.read_bytes()).hexdigest(),
        },
        "build": BUILD,
    }
    header = json.dumps(metadata, separators=(",", ":"))
    return header[:-1] + ',"controls":{\n' + ",\n".join(blocks) + "\n}}\n"


if __name__ == "__main__":
    OUTPUT.write_text(generate(Path(sys.argv[1])), encoding="utf-8", newline="\n")
