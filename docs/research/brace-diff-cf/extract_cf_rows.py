#!/usr/bin/env python3
"""Extract raw brace payloads from a CF archive for offline comparison.

The script uses the repository binary only as a CF container reader:

* `ibcmd cf inspect` lists archive elements;
* `ibcmd cf extract` unpacks each element;
* `ibcmd cf export` is run into a temporary directory only to read
  `ConfigDumpInfo.xml` and map storage names/UUIDs to logical metadata names.
  The exported XML is removed afterwards; only raw `rows/NNN.bin` and
  `manifest.json` stay in the output directory.

The input CF and the output directory are supplied by the caller. Do not place
private CF files or extracted rows under the repository.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET


def decode_json(raw: bytes):
    for encoding in ("utf-8-sig", "utf-16", "utf-8"):
        try:
            return json.loads(raw.decode(encoding))
        except Exception:
            continue
    raise RuntimeError(f"cannot decode ibcmd JSON output ({len(raw)} bytes)")


def run_json(ibcmd: pathlib.Path, args: list[str]):
    proc = subprocess.run(
        [str(ibcmd), *args],
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"{ibcmd} {' '.join(args)} failed with code {proc.returncode}:\n"
            f"{proc.stderr.decode('utf-8', errors='replace')}"
        )
    return decode_json(proc.stdout)


def read_export_names(ibcmd: pathlib.Path, cf: pathlib.Path) -> dict[str, str]:
    """Return storage id -> logical metadata name from ConfigDumpInfo.xml."""
    with tempfile.TemporaryDirectory(prefix="brace-diff-export-") as tmp:
        out = pathlib.Path(tmp)
        proc = subprocess.run(
            [str(ibcmd), "cf", "export", str(cf), str(out), "--overwrite"],
            capture_output=True,
            check=False,
        )
        path = out / "ConfigDumpInfo.xml"
        # Older archives may export partially (or with opaque rows) while
        # still writing ConfigDumpInfo.xml; the name map is all we need here.
        # If the export cannot produce it at all, keep storage names and let
        # the caller map rows from their brace headers.
        if not path.exists():
            return {}
        root = ET.parse(path).getroot()
        names: dict[str, str] = {}
        for element in root.iter():
            if element.tag.endswith("Metadata") and "name" in element.attrib and "id" in element.attrib:
                names[element.attrib["id"]] = element.attrib["name"]
        return names


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ibcmd", default="target/debug/ibcmd-rs.exe", help="path to ibcmd-rs binary")
    parser.add_argument("--cf", required=True, help="input .cf archive")
    parser.add_argument("--out", required=True, help="output directory for raw rows")
    parser.add_argument("--overwrite", action="store_true", help="replace an existing output directory")
    args = parser.parse_args()

    ibcmd = pathlib.Path(args.ibcmd).resolve()
    cf = pathlib.Path(args.cf)
    out = pathlib.Path(args.out)
    if not ibcmd.exists():
        raise SystemExit(f"binary not found: {ibcmd}")
    if not cf.exists():
        raise SystemExit(f"CF not found: {cf}")
    if out.exists():
        if not args.overwrite:
            raise SystemExit(f"output directory exists (use --overwrite): {out}")
        shutil.rmtree(out)
    rows_dir = out / "rows"
    rows_dir.mkdir(parents=True)

    names = read_export_names(ibcmd, cf)
    info = run_json(ibcmd, ["cf", "inspect", str(cf)])
    elements = info.get("elements", [])
    manifest = []
    with tempfile.TemporaryDirectory(prefix="brace-diff-extract-") as tmp:
        tmp_root = pathlib.Path(tmp)
        for element in elements:
            index = element["index"]
            storage_name = element["name"]
            element_dir = tmp_root / str(index)
            proc = subprocess.run(
                [str(ibcmd), "cf", "extract", str(cf), storage_name, str(element_dir)],
                capture_output=True,
                check=False,
            )
            if proc.returncode != 0:
                raise RuntimeError(
                    f"cf extract {storage_name} failed with code {proc.returncode}:\n"
                    f"{proc.stderr.decode('utf-8', errors='replace')}"
                )
            unpacked = (element_dir / "unpacked.bin").read_bytes()
            target = rows_dir / f"{index:03d}.bin"
            target.write_bytes(unpacked)
            logical = names.get(storage_name)
            if logical is None:
                if storage_name.startswith("root"):
                    logical = "ROOT"
                elif storage_name == "version":
                    logical = "VERSION"
                elif storage_name == "versions":
                    logical = "VERSIONS"
                elif storage_name == "deleted":
                    logical = "DELETED"
                else:
                    logical = storage_name
            manifest.append(
                {
                    "index": index,
                    "storage_name": storage_name,
                    "logical_name": logical,
                    "bytes": len(unpacked),
                    "sha256": hashlib.sha256(unpacked).hexdigest(),
                }
            )
    (out / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"extracted {len(manifest)} rows into {rows_dir}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:
        print(f"error: {error}", file=sys.stderr)
        sys.exit(1)
