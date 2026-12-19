#!/usr/bin/env python3
"""Compare raw brace rows extracted from two CF archives.

The comparison ignores:
* metadata headers (`MdObject` tuples) — replaced by `<HEADER:name>`;
* all UUIDs — replaced by `<UUID>`;
* storage layout/order unrelated to structural differences.

Everything else is compared positionally in the parsed brace tree:
record revision tags, tuple arities, numbers, booleans, strings, nested
collections, and type-description payloads. The script prints a per-object
list of changed paths and values. Run `extract_cf_rows.py` first for both CFs.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys

UUID_RE = re.compile(
    r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}"
)


def parse_brace(text: str):
    text = text.lstrip("\ufeff")
    pos = 0
    length = len(text)

    def skip_space():
        nonlocal pos
        while pos < length and text[pos] in " \t\r\n":
            pos += 1

    def parse_value():
        nonlocal pos
        skip_space()
        if pos >= length:
            raise ValueError("unexpected end of brace text")
        char = text[pos]
        if char == "{":
            pos += 1
            items = []
            skip_space()
            if pos < length and text[pos] == "}":
                pos += 1
                return items
            while True:
                items.append(parse_value())
                skip_space()
                if pos < length and text[pos] == ",":
                    pos += 1
                    continue
                if pos < length and text[pos] == "}":
                    pos += 1
                    return items
                raise ValueError(f"expected ',' or '}}' at {pos}: {text[pos:pos + 30]!r}")
        if char == '"':
            pos += 1
            chars = []
            while pos < length:
                if text[pos] == '"':
                    if pos + 1 < length and text[pos + 1] == '"':
                        chars.append('"')
                        pos += 2
                    else:
                        pos += 1
                        return ("str", "".join(chars))
                else:
                    chars.append(text[pos])
                    pos += 1
            raise ValueError("unterminated string")
        start = pos
        while pos < length and text[pos] not in ",}{":
            pos += 1
        return text[start:pos].strip()

    tree = parse_value()
    skip_space()
    if pos != length:
        raise ValueError(f"trailing text at {pos}")
    return tree


def is_uuid(value) -> bool:
    return isinstance(value, str) and UUID_RE.fullmatch(value) is not None


def is_header(value) -> bool:
    return (
        isinstance(value, list)
        and len(value) >= 5
        and isinstance(value[0], str)
        and value[0] in ("0", "1", "2", "3")
        and isinstance(value[1], list)
        and len(value[1]) == 3
        and value[1][1] == "0"
        and is_uuid(value[1][2])
        and isinstance(value[2], tuple)
        and value[2][0] == "str"
    )


def mask_string(value: str) -> str:
    return UUID_RE.sub("<UUID>", value)


def normalize(value):
    if isinstance(value, list):
        if is_header(value):
            return ["<HEADER>", value[2][1]]
        return [normalize(item) for item in value]
    if isinstance(value, tuple):
        return ("str", mask_string(value[1]))
    if is_uuid(value):
        return "<UUID>"
    return mask_string(str(value))


def header_revisions(tree) -> list[tuple[int, str, str]]:
    found: list[tuple[int, str, str]] = []

    def walk(value):
        if isinstance(value, list):
            if is_header(value):
                found.append((len(value), value[0], value[2][1]))
                return
            for item in value:
                walk(item)

    walk(tree)
    return found


def structural_diff(a, b, path="", limit=None):
    changes = []
    if type(a) is not type(b):
        return [(path, a, b)]
    if isinstance(a, list):
        if len(a) != len(b):
            changes.append((f"{path}.len", len(a), len(b)))
        for index in range(min(len(a), len(b))):
            if limit is not None and len(changes) >= limit:
                break
            changes.extend(structural_diff(a[index], b[index], f"{path}[{index}]", limit))
    elif a != b:
        changes.append((path, a, b))
    return changes


def short(value, width=100) -> str:
    text = str(value).replace("\r", "\\r").replace("\n", "\\n")
    return text if len(text) <= width else text[: width - 3] + "..."


def load_rows(directory: pathlib.Path) -> dict[str, dict]:
    manifest = json.loads((directory / "manifest.json").read_text(encoding="utf-8"))
    rows = {}
    for entry in manifest:
        raw = (directory / "rows" / f"{entry['index']:03d}.bin").read_bytes()
        try:
            tree = parse_brace(raw.decode("utf-8-sig"))
        except (UnicodeDecodeError, ValueError):
            continue
        rows[entry["logical_name"]] = {
            "tree": tree,
            "headers": header_revisions(tree),
        }
    return rows


def first_header_name(row: dict) -> str | None:
    return row["headers"][0][2] if row["headers"] else None


def align_rows(rows_a: dict[str, dict], rows_b: dict[str, dict]):
    """Match rows by logical name, then uniquely by first brace-header name.

    Older archives may have no ConfigDumpInfo.xml, so extracted rows keep
    storage UUIDs as names. Their brace headers still carry unique object names
    that match the newer archive's logical names.
    """
    used_a: set[str] = set()
    used_b: set[str] = set()
    matched = []
    for name in sorted(set(rows_a) & set(rows_b)):
        matched.append((name, rows_a[name], rows_b[name]))
        used_a.add(name)
        used_b.add(name)

    def unique_headers(rows, used):
        index: dict[str, list[str]] = {}
        for key, row in rows.items():
            if key in used:
                continue
            header = first_header_name(row)
            if header is not None:
                index.setdefault(header, []).append(key)
        return {header: keys[0] for header, keys in index.items() if len(keys) == 1}

    headers_a = unique_headers(rows_a, used_a)
    headers_b = unique_headers(rows_b, used_b)
    for header in sorted(set(headers_a) & set(headers_b)):
        key_a = headers_a[header]
        key_b = headers_b[header]
        if key_a in used_a or key_b in used_b:
            continue
        display = key_b if not is_uuid(key_b) else (key_a if not is_uuid(key_a) else f"header:{header}")
        matched.append((display, rows_a[key_a], rows_b[key_b]))
        used_a.add(key_a)
        used_b.add(key_b)
    matched.sort(key=lambda item: item[0])
    unmatched_a = sorted(set(rows_a) - used_a)
    unmatched_b = sorted(set(rows_b) - used_b)
    return matched, unmatched_a, unmatched_b


def compare(rows_a: dict[str, dict], rows_b: dict[str, dict]):
    matched, unmatched_a, unmatched_b = align_rows(rows_a, rows_b)
    report = []
    for name, row_a, row_b in matched:
        headers_a = row_a["headers"]
        headers_b = row_b["headers"]
        changes = structural_diff(
            normalize(row_a["tree"]),
            normalize(row_b["tree"]),
        )
        if not changes:
            continue
        report.append(
            {
                "name": name,
                "headers_a": headers_a,
                "headers_b": headers_b,
                "changes": changes,
            }
        )
    return report, unmatched_a, unmatched_b


def print_report(report: list[dict]) -> None:
    for item in report:
        print(f"\n### {item['name']}")
        if item["headers_a"] or item["headers_b"]:
            print(
                f"headers A: {[(arity, tag) for arity, tag, _ in item['headers_a']]}\n"
                f"headers B: {[(arity, tag) for arity, tag, _ in item['headers_b']]}"
            )
        grouped: dict[tuple[str, str], list[str]] = {}
        for path, old, new in item["changes"]:
            key = (short(old, 80), short(new, 80))
            grouped.setdefault(key, []).append(path)
        for (old, new), paths in grouped.items():
            if len(paths) == 1:
                print(f"  {paths[0]}: {old} => {new}")
            else:
                sample = ", ".join(paths[:3])
                suffix = "" if len(paths) <= 3 else f", ... (+{len(paths) - 3})"
                print(f"  [{len(paths)}x] {old} => {new}: {sample}{suffix}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--a", required=True, help="directory produced by extract_cf_rows.py for the first CF")
    parser.add_argument("--b", required=True, help="directory produced by extract_cf_rows.py for the second CF")
    parser.add_argument("--json", help="optional path for machine-readable JSON report")
    args = parser.parse_args()

    rows_a = load_rows(pathlib.Path(args.a))
    rows_b = load_rows(pathlib.Path(args.b))
    print(
        f"decoded rows A: {len(rows_a)}, B: {len(rows_b)}, "
        f"common: {len(set(rows_a) & set(rows_b))}"
    )
    report, unmatched_a, unmatched_b = compare(rows_a, rows_b)
    print(f"objects with structural differences (headers/UUIDs ignored): {len(report)}")
    if unmatched_a or unmatched_b:
        print(f"unmatched rows A: {unmatched_a}")
        print(f"unmatched rows B: {unmatched_b}")
    print_report(report)
    if args.json:
        pathlib.Path(args.json).write_text(
            json.dumps(report, ensure_ascii=False, indent=2, default=str) + "\n",
            encoding="utf-8",
        )
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:
        print(f"error: {error}", file=sys.stderr)
        sys.exit(1)
