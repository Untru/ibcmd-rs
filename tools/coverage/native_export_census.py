"""Compare an existing ibcmd-rs export with a frozen native XML reference."""
import argparse
import hashlib
import json
from pathlib import Path
from xml.etree import ElementTree as ET


def digest(data):
    return hashlib.sha256(data).hexdigest()


def inventory(root):
    return {p.relative_to(root).as_posix(): digest(p.read_bytes())
            for p in root.rglob("*") if p.is_file()}


def compare(left, right):
    return {
        "equal": sum(left[k] == right[k] for k in left.keys() & right.keys()),
        "changed": sorted(k for k in left.keys() & right.keys() if left[k] != right[k]),
        "missing": sorted(left.keys() - right.keys()),
        "extra": sorted(right.keys() - left.keys()),
    }


def xml_fields(path):
    """Index XML names by expanded name and sibling occurrence within that name."""
    fields = {}

    def visit(node, key):
        fields[key] = node.text if node.text and node.text.strip() else ""
        for name, value in node.attrib.items():
            fields[f"{key}/@{name}"] = value
        counts = {}
        for child in node:
            counts[child.tag] = counts.get(child.tag, 0) + 1
            visit(child, f"{key}/{child.tag}[{counts[child.tag]}]")

    if path.is_file():
        root = ET.parse(path).getroot()
        visit(root, root.tag)
    return fields


def field_census(left, right, names):
    counts = dict(equal=0, changed=0, missing=0, extra=0)
    differences = {}
    for name in sorted(names):
        if not name.endswith(".xml"):
            continue
        before, after = xml_fields(left / name), xml_fields(right / name)
        delta = compare(before, after)
        counts["equal"] += delta["equal"]
        for status in ("changed", "missing", "extra"):
            counts[status] += len(delta[status])
            for key in delta[status]:
                differences.setdefault(name, {})[key] = [before.get(key), after.get(key)]
    return counts, differences


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", required=True, type=Path,
                        help="Previously saved native XML tree (read-only)")
    parser.add_argument("--candidate-export", required=True, type=Path,
                        help="Previously exported ibcmd-rs XML tree (read-only)")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    native, ours, root = (p.resolve() for p in (args.reference, args.candidate_export, args.out))
    if native == ours or native.is_relative_to(ours) or ours.is_relative_to(native):
        parser.error("Expected two distinct, non-overlapping export trees")
    for source in (native, ours):
        if not (source / "Configuration.xml").is_file():
            parser.error(f"Configuration.xml is absent: {source}")
        if root.is_relative_to(source) or source.is_relative_to(root):
            parser.error("Report directory must be outside both source trees")
    if root.exists():
        parser.error("Report directory already exists")
    xml_version = ET.parse(native / "Configuration.xml").getroot().attrib["version"]
    expected = inventory(native)
    actual = inventory(ours)
    counts, differences = field_census(native, ours, expected.keys() | actual.keys())
    # Re-read both inventories before publishing: a concurrent source edit is
    # not a meaningful comparison against the frozen reference.
    if expected != inventory(native) or actual != inventory(ours):
        raise ValueError("An input tree changed during comparison")
    result = {
        "mode": "read-only-saved-trees",
        "xml_version": xml_version,
        "source_xml": compare(expected, actual),
        "xml_field_counts": counts,
        "reference_files": len(expected),
        "candidate_files": len(actual),
        "reference_inventory_sha256": digest(json.dumps(expected, sort_keys=True).encode()),
        "candidate_inventory_sha256": digest(json.dumps(actual, sort_keys=True).encode()),
    }
    root.mkdir(parents=True, exist_ok=False)
    (root / "field-differences.json").write_text(
        json.dumps(differences, ensure_ascii=False, indent=2), encoding="utf-8")
    (root / "census.json").write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n",
                                      encoding="utf-8")


if __name__ == "__main__":
    main()
