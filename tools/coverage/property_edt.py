"""Replay the explicit #1437 pilot values through XML -> EDT -> XML.

Run with a verified ibcmd-rs executable and the pinned fixture checkout:
    python -B tools/coverage/property_edt.py EXE REPORT --sha256 HEX

This tests conversion of ordinary objects. No native EDT oracle, database
apply, inherited properties or defaults for missing XML are inferred here.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET

from fixture_paths import ROOT, check_identity, git
import property_pilot as pilot


def controls():
    # Reuse only the input recipes, never a CF result or its denominator.
    return [c for c in pilot.cases() if c.operation == "new_cf" and c.new is not None]


def observe(folder, path, *, edt):
    kind = "CommonModule" if path == pilot.MODULE else "Catalog"
    fields = (pilot.CLIENT, "Server") if kind == "CommonModule" else (
        "CheckUnique", "Autonumbering", "CodeLength", "LevelCount")
    name = Path(path).stem
    if edt:
        obj = props = ET.parse(folder / "src" / (kind + "s") / name / (name + ".mdo")).getroot()
        if obj.tag.split("}")[-1] != kind:
            raise ValueError(f"expected {kind} in {path}")
    else:
        obj, = ET.parse(folder / path).getroot().findall("{*}" + kind)
        props, = obj.findall("{*}Properties")
    values = {"uuid": obj.attrib["uuid"]}
    for field in ("Name", *fields):
        tag = field[0].lower() + field[1:] if edt else field
        nodes = props.findall("{*}" + tag)
        if len(nodes) > 1:
            raise ValueError(f"duplicate {tag} in {path}")
        values["name" if field == "Name" else field] = (nodes[0].text or "") if nodes else None
    if values["name"] != name:
        raise ValueError(f"wrong name in {path}")
    return values


def clean_input(project, clean):
    # Otherwise a lossless replay can mask a dropped value in the MDO.
    shutil.copytree(project, clean, ignore=shutil.ignore_patterns(".ibcmd-provenance"))


def sparse(values):
    result = dict(values)
    for key in ("CheckUnique", "Autonumbering", pilot.CLIENT, "Server"):
        if result.get(key) == "false":
            result[key] = None
    if result.get("CodeLength") == "0":
        result["CodeLength"] = None
    return result


def measure(binary, build, case, work):
    dialect = "2.20" if build == "8.3.27.2214" else "2.21"
    profiles = {"xml": "xml-" + dialect,
                "edt": "edt-2025.2-xml-2.20" if dialect == "2.20" else "edt-2025.2.3-xml-2.21"}
    source, project, clean, returned = (work / d for d in ("input", "project", "clean", "returned"))
    zero = case.path == pilot.ZERO
    pilot.small_tree(pilot.combined(build) / "native", source, zero=zero)
    pilot.change(source / pilot.MODULE, "Server", case.server)
    pilot.edit(source, case)
    paths = [pilot.ZERO if zero else pilot.CATALOG, pilot.MODULE]
    initial = {path: observe(source, path, edt=False) for path in paths}
    if (initial[case.path][case.field] != case.new or initial[pilot.MODULE]["Server"] != case.server
            or any(v in (None, "") for item in initial.values() for v in item.values())):
        raise ValueError(f"wrong input for {case}")
    before = pilot.tree_digest(source)

    def convert(src, dst, frm, to):
        pilot.run(binary, work, "convert", src, dst, "--source-format", frm, "--target-format", to,
                  "--source-profile", profiles[frm], "--target-profile", profiles[to])

    convert(source, project, "xml", "edt")
    clean_input(project, clean)
    middle = {path: observe(clean, path, edt=True) for path in paths}
    convert(clean, returned, "edt", "xml")
    after = pilot.tree_digest(returned)
    return dict(profiles=profiles, input=initial, edt=middle, input_sha256=before, returned_sha256=after,
                exact=before == after == pilot.tree_digest(source)
                and all(middle[p] == sparse(initial[p]) for p in paths))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--sha256", required=True)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if pilot.digest(binary) != args.sha256 or args.report.exists():
        parser.error("verify the binary digest and choose a new report path")
    version = subprocess.check_output([binary, "--telemetry", "--version"], text=True).strip()
    if not version.startswith("ibcmd-rs "):
        parser.error("unexpected executable")
    fixtures = check_identity(ROOT)
    rows = []
    for build in pilot.BUILDS:
        for case in controls():
            row = dict(build=build, field=case.field, server=case.server, value=case.new, exact=False)
            before = shutil.disk_usage(tempfile.gettempdir()).free
            if before < 1024**3:
                raise RuntimeError("less than 1 GiB free on the temporary volume")
            with tempfile.TemporaryDirectory(prefix="property-edt-") as root:
                work = Path(root)
                try:
                    row.update(measure(binary, build, case, work))
                except subprocess.TimeoutExpired as error:
                    row["error"] = f"conversion timed out after {error.timeout} seconds"
                except (OSError, RuntimeError, ValueError, KeyError, ET.ParseError) as error:
                    row["error"] = str(error).replace(root, "<work>")[:800]
                size = sum(p.stat().st_size for p in work.rglob("*") if p.is_file())
            if work.exists():
                raise RuntimeError(f"scratch survived: {work}")
            row["cleanup"] = dict(root=root, bytes=size, removed=True, free_before=before,
                                  free_after=shutil.disk_usage(work.parent).free)
            rows.append(row)
    if pilot.digest(binary) != args.sha256:
        raise ValueError("executable changed during measurement")
    passed = sum(row["exact"] for row in rows)
    with args.report.open("x", encoding="utf8") as stream:
        json.dump(dict(version=version, binary_sha256=args.sha256, fixtures=git(fixtures, "rev-parse", "HEAD"),
                       passed=passed, rows=rows), stream, indent=2)
    if passed != 33 or len(rows) != 33:
        raise SystemExit(f"exact {passed} of {len(rows)} cases, expected 33")


if __name__ == "__main__":
    main()
