"""Round-trip the original CovCombined upgrade and its cross-feature successor."""
from pathlib import Path
import subprocess
import sys
import xml.etree.ElementTree as ET

from check_extension_transitions import FORM, RIGHTS, TEMPLATE, normalized, require, rights, schema

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests/fixtures/1c-fixtures/tools/coverage"))
from combined_update import generate, owner_case


def role(path):
    root = ET.parse(path).getroot()
    require(rights(path) == [("Document.Probe01", "Read", "true"),
                             ("Document.Probe02", "Read", "true")], "probe document rights")
    # Object order is immaterial. Keep the root attributes and each complete right.
    objects = root.findall("{*}object")
    for obj in objects:
        root.remove(obj)
    root.extend(sorted(objects, key=lambda e: e.findtext("{*}name")))
    return normalized(root)


def compare(source, output, version, count):
    def files(tree):
        return {p.relative_to(tree).as_posix() for p in tree.rglob("*") if p.is_file()}
    paths, actual = files(source), files(output)
    require(len(paths) == count and actual == paths, f"{version}: file set {paths ^ actual}")
    conf = ET.parse(output / "Configuration.xml").getroot()[0]
    require(conf.findtext("{*}Properties/{*}Version") == version, f"{version}: wrong CFE version")
    if version == "1.2.0.9":
        require({RIGHTS, TEMPLATE, FORM} <= paths, "missing report assets")
        require(ET.parse(output / FORM).find("{*}BaseForm") is not None, "missing inherited form")
    for path in sorted(paths):
        a, b = source / path, output / path
        if path == RIGHTS:
            equal = role(a) == role(b)
        elif path == FORM:
            equal = normalized(ET.parse(a).getroot()) == normalized(ET.parse(b).getroot())
        elif path == TEMPLATE:
            equal = schema(a) == schema(b)
        else:
            equal = a.read_bytes() == b.read_bytes()
        require(equal, f"{version}: changed {path}")


def run(exe, platform, root, different_names):
    generate(platform, root)
    base = root / "owners"
    owner_case(root / "combined-base", base, different_names=different_names)

    def cf(action, source, target, context, previous=None, refused=False):
        args = [exe, "cf", action, source, target, "--platform", platform,
                "--base-source", context, "--no-prompt"]
        if previous:
            args.extend(["--source-cfe", previous])
        if action == "export":
            args.append("--fail-on-opaque")
        result = subprocess.run(args, capture_output=True)
        message = (result.stdout + result.stderr).decode("utf-8", "replace")
        if refused:
            require(result.returncode == 2 and not target.exists() and all(
                part in message for part in ("extension_compile_failed",
                                             "ambiguous main-configuration reference UUID",
                                             "SharedTag", "OtherTag")),
                    f"{platform}: review owner resolution against #1196: {message}")
        else:
            require(result.returncode == 0, f"{platform}/{action}/{target.name}: {message}")

    before, update, combined = (root / f"{case}.cfe" for case in ("before", "update", "combined"))
    if not different_names:
        cf("export", before, root / "original", root / "base")
        compare(root / "before", root / "original", "1.2.0.7", 55)
    cf("bootstrap", root / "update", update, root / "base", before)
    if different_names:
        cf("bootstrap", root / "combined", combined, base, update, refused=True)
        return
    cf("export", update, root / "updated", root / "base")
    compare(root / "update", root / "updated", "1.2.0.8", 57)
    cf("bootstrap", root / "combined", combined, base, update)
    cf("export", combined, root / "out", base)
    compare(root / "combined", root / "out", "1.2.0.9", 63)
    cf("bootstrap", root / "out", root / "repeat.cfe", base, combined)
    cf("export", root / "repeat.cfe", root / "repeat", base)
    compare(root / "combined", root / "repeat", "1.2.0.9", 63)


if __name__ == "__main__":
    require(sys.argv[4] in ("same", "distinct"), "unknown owner case")
    run(sys.argv[1], sys.argv[2], Path(sys.argv[3]), sys.argv[4] == "distinct")
