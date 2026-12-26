"""Measure the #1437 property transitions with a verified ibcmd-rs executable."""
import argparse
import base64
from collections import Counter
from dataclasses import asdict, dataclass, fields
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET

from fixture_paths import ROOT, check_identity, fixture_root, git

BUILDS = ("8.3.27.2214", "8.5.1.1150", "8.5.1.1529")
CLIENT = "ClientOrdinaryApplication"
MODULE = "CommonModules/CovServer_true.xml"
CATALOG = "Catalogs/CovTemplate.xml"
ZERO = "Catalogs/CovCodeLength_0__InputByStringDescription.xml"
# Exact tree, changed tree, refusal per profile. Descriptive only.
PILOT = {
    "new_cf": (11, 3, 5), "small_cf": (5, 0, 20), "saved_cf": (2, 0, 9),
    "new_file": (11, 0, 8), "full_file": (2, 0, 10), "partial_file": (2, 0, 2),
}


def combined(build):
    return fixture_root() / "coverage" / build / "combined"


@dataclass(frozen=True)
class Case:
    operation: str
    field: str
    old: str | None
    new: str | None
    server: str = "true"
    short: bool = False

    @property
    def unchanged(self):
        return self.old is not None and self.old == self.new

    @property
    def path(self):
        if self.field == CLIENT:
            return MODULE
        return ZERO if self.new == "0" else CATALOG


COMMENT = Case("small_cf", "Comment", "", "Coverage1437")


def transitions():
    yield "CheckUnique", "true", "true", "false"
    yield "Autonumbering", "true", "true", "false"
    yield "CodeLength", "true", "9", "11"
    yield "LevelCount", "true", "2", "3"
    for server in ("true", "false"):
        yield CLIENT, server, "true", "false"


def cases():
    for operation in ("new_cf", "new_file"):
        for server in ("true", "false"):
            yield Case(operation, CLIENT, None, "true", server)
        for field, server, _, second in transitions():
            yield Case(operation, field, None, second, server)
            yield Case(operation, field, None, None, server)
        yield Case(operation, "LevelCount", None, "1")
        yield Case(operation, "CodeLength", None, "3")
        yield Case(operation, "CodeLength", None, "0")
        for field in ("LevelCount", CLIENT):
            yield Case(operation, field, None, None, short=True)

    for operation in ("small_cf", "saved_cf", "full_file"):
        yield Case(operation, "CheckUnique", "true", "true")
        for field, server, first, second in transitions():
            if server == "false" and operation != "small_cf":
                continue
            yield Case(operation, field, first, second, server)
            yield Case(operation, field, first, None, server)
            if operation == "small_cf":
                yield Case(operation, field, second, first, server)
                yield Case(operation, field, second, None, server)
    yield Case("full_file", CLIENT, "false", None)
    for old, new in (("true", "false"), ("false", "true")):
        yield Case("partial_file", CLIENT, old, new)
        yield Case("partial_file", CLIENT, old, None)


def catalog_presence():
    """Additional #1475 controls, outside the fixed historical denominator."""
    for operation in ("new_cf", "new_file", "small_cf", "full_file", "partial_file"):
        creating = operation.startswith("new_")
        for field, _, first, second in transitions():
            if field == CLIENT:
                continue
            for old, explicit in [(first, second), (second, first)]:
                yield Case(operation, field, None if creating else old, explicit)
                if not creating or old == first:
                    for invalid in (None, ""):
                        yield Case(operation, field, None if creating else old, invalid)
        # Both endpoints use the same description-only catalog and UUID.
        yield Case(operation, "CodeLength", None if creating else "9", "0")


def reset_probes():
    # Keep explicit empty elements out of the historical 90-case denominator.
    for field, server, first, _ in transitions():
        yield Case("small_cf", field, first, "", server)


def replace_once(data, old, new):
    if data.count(old) != 1:
        raise ValueError(f"expected a unique match for {old[:80]!r}")
    return data.replace(old, new)


def small_tree(native, tree, zero=False):
    catalog = ZERO if zero else CATALOG
    languages = sorted((native / "Languages").glob("*.xml"))
    if len(languages) != 2:
        raise ValueError("the pilot expects two languages")
    for path in [catalog, MODULE, *(p.relative_to(native) for p in languages)]:
        (tree / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(native / path, tree / path)
    data = (native / "Configuration.xml").read_bytes()
    children = data.split(b"<ChildObjects>")[1].split(b"</ChildObjects>")[0]
    names = [f"<Language>{p.stem}</Language>" for p in languages]
    names += [f"<Catalog>{Path(catalog).stem}</Catalog>", "<CommonModule>CovServer_true</CommonModule>"]
    keep = [line for line in children.splitlines(True) if line.strip().decode() in names]
    if len(keep) != 4:
        raise ValueError("wrong set of pilot objects")
    data = replace_once(data, children, b"\r\n" + b"".join(keep) + b"\t\t")
    (tree / "Configuration.xml").write_bytes(data)


def change(path, name, value):
    data = path.read_bytes()
    line, = [s for s in data.splitlines(True) if s.strip().startswith(f"<{name}>".encode())]
    updated = b""
    if value is not None:
        updated = line.replace(line.strip(), f"<{name}>{value}</{name}>".encode())
    path.write_bytes(replace_once(data, line, updated))


def edit(tree, case):
    path = tree / case.path
    if case == COMMENT:
        path.write_bytes(replace_once(path.read_bytes(), b"<Comment/>",
                                      f"<Comment>{case.new}</Comment>".encode()))
    elif case.short:
        data = path.read_bytes()
        start = b"<Comment/>" if case.field == CLIENT else b"</Name>"
        rest = data.split(start)[1].split(b"</Properties>")[0]
        path.write_bytes(replace_once(data, rest, b"\r\n\t\t"))
    else:
        change(path, case.field, case.new)


def read(tree, case):
    obj, = ET.parse(tree / case.path).getroot()
    properties = obj.find("{*}Properties")
    field = properties.find("{*}" + case.field)
    return dict(uuid=obj.attrib["uuid"], present=field is not None,
                value=None if field is None else (field.text or ""))


def compare_reference(case, state, expected):
    if state != expected:
        raise ValueError(f"{case.field}: observed {state}, expected {expected}")


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def tree_digest(tree):
    files = {f.relative_to(tree).as_posix(): digest(f) for f in tree.rglob("*")
             if f.is_file() and f.name != "ConfigDumpInfo.xml"}
    if not files:
        raise ValueError(f"empty tree: {tree.name}")
    return sha256(json.dumps(files, sort_keys=True).encode()).hexdigest()


def run(binary, cwd, *args, measure=False):
    result = subprocess.run([binary, "--telemetry", *args], cwd=cwd,
                            stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
    if result.returncode == 0:
        return None
    if measure and args[0] == "cf" and result.returncode == 2:
        error = json.loads(result.stderr)["errors"][0]
        if error["code"] in ("load_failed", "base_free_compile_failed", "no_changes"):
            return dict(exit=result.returncode, code=error["code"])
    if measure and args[:4] == ("infobase", "config", "import", "files") and result.returncode == 1:
        # Telemetry may append report instructions to the diagnostic.
        errors = [line for line in result.stderr.splitlines() if line.startswith(b"[ERROR]")]
        if errors == [
            b"[ERROR] selected Catalog descriptor compilation is not yet supported on this backend; nothing written"
        ]:
            return dict(exit=1, code="selected_catalog_unsupported")
    if measure and args[0] == "infobase" and result.returncode in (255, 4294967295, -1):
        if b"[ERROR]" in result.stderr:
            return dict(exit=result.returncode, code="file_error")
    raise RuntimeError(f"{args}: exit {result.returncode} {result.stderr[:1000]!r}")


def write_cf(binary, work, build, *, base, source, output, export, unchanged=False):
    platform = ("--platform", build)
    if base is None:
        cmd = ("cf", "bootstrap", "--base-free", source, output)
    else:
        original = digest(base)
        cmd = ("cf", "load", source, output, "--base", base)
    error = run(binary, work, *cmd, *platform, measure=True)
    if base is not None and digest(base) != original:
        raise ValueError("base CF changed")
    if error:
        if (work / output).exists():
            raise ValueError("output CF published after refusal")
        if error["code"] == "no_changes" and unchanged:
            run(binary, work, "cf", "export", base, export, *platform)
            if tree_digest(work / export) != tree_digest(work / source):
                raise ValueError("base export differs from unchanged control")
    else:
        run(binary, work, "cf", "export", output, export, *platform)
    return error


def measure_cf(binary, work, build, case, saved):
    base = None
    if case.operation == "saved_cf":
        base = saved / "base.cf"
    elif case.operation == "small_cf":
        platform = ("--platform", build)
        base = work / "base.cf"
        run(binary, work, "cf", "bootstrap", "--base-free", "src", base, *platform)
        run(binary, work, "cf", "export", base, "before", *platform)
        if tree_digest(work / "before") != tree_digest(work / "src"):
            raise ValueError(f"{case}: initial CF export differs from source")
    return write_cf(binary, work, build, base=base, source="edit", output="out.cf",
                    export="after", unchanged=case.unchanged)


def reverse_saved(binary, work, build, case, prior_sha256):
    # Start with the edited CF and its own export, including the new dump info.
    forward = work / "out.cf"
    change(work / "after" / case.path, case.field, case.old)
    if tree_digest(work / "after") != prior_sha256:
        raise ValueError(f"{case}: reverse input differs from the original tree")
    base_hash = digest(forward)
    error = write_cf(binary, work, build, base=forward, source="after",
                     output="return.cf", export="returned")
    if error:
        return dict(base_sha256=base_hash, result="refused", error=error)
    output = tree_digest(work / "returned")
    return dict(base_sha256=base_hash, output_sha256=output,
                result="exact" if output == prior_sha256 else "changed")


def measure_file(binary, work, build, case):
    db = ("--db-path=db", "--platform=" + build)
    create = ("infobase", "create", *db, "--locale=ru_RU", "--apply")
    export = ("infobase", "config", "export", *db)
    if case.operation == "new_file":
        error = run(binary, work, *create, "--import=edit", measure=True)
        if error:
            # Creation precedes import. The integration test checks the two
            # configuration tables inside any retained empty database.
            error["database_created"] = (work / "db/1Cv8.1CD").exists()
            return error
    else:
        run(binary, work, *create, "--import=src")
        run(binary, work, *export, "before")
        if tree_digest(work / "before") != tree_digest(work / "src"):
            raise ValueError("initial File export differs from source")
        selection = ("files", *db, "--base-dir=edit", "--partial", case.path)
        args = selection if case.operation == "partial_file" else (*db, "edit")
        database = work / "db/1Cv8.1CD"
        before = digest(database)
        error = run(binary, work, "infobase", "config", "import", *args, measure=True)
        if error and digest(database) != before:
            raise ValueError("File database changed after refused import")
    run(binary, work, *export, "after")
    if error and tree_digest(work / "before") != tree_digest(work / "after"):
        raise ValueError("File export changed after refused import")
    return error


def observe(binary, work, build, case, saved, *, without_dump_info=False):
    src, edited, after = (work / name for name in ("src", "edit", "after"))
    if case.operation == "saved_cf":
        src = saved / "src"
    else:
        small_tree(combined(build) / "native", src, case.path == ZERO)
        if case.server == "false":
            change(src / MODULE, "Server", case.server)
        if case.old is not None and case != COMMENT:
            change(src / case.path, case.field, case.old)
    prior = read(src, case)
    server = ET.parse(src / MODULE).findtext(".//{*}Properties/{*}Server")
    if server != case.server:
        raise ValueError(f"{case}: unexpected Server={server}")
    if case.old is not None and prior["value"] != case.old:
        raise ValueError(f"{case}: unexpected starting state {prior}")
    shutil.copytree(src, edited)
    dump_info = edited / "ConfigDumpInfo.xml"
    if without_dump_info:
        dump_info.unlink()
    edit(edited, case)
    requested = read(edited, case)
    compare_reference(case, requested, dict(prior, present=case.new is not None, value=case.new))
    row = dict(asdict(case), input_sha256=tree_digest(edited), input=requested,
               prior_sha256=tree_digest(src) if case.old is not None else None,
               independent="missing operation-specific reference", origin="ibcmd-rs",
               requested_file=case.path, dump_info_sha256=digest(dump_info) if dump_info.exists() else None)
    row["server_input"] = ET.parse(edited / MODULE).findtext(".//{*}Properties/{*}Server")
    if case.unchanged and row["prior_sha256"] != row["input_sha256"]:
        raise ValueError(f"{case}: control input was modified")
    if case.operation.endswith("_cf"):
        error = measure_cf(binary, work, build, case, saved)
    else:
        error = measure_file(binary, work, build, case)
    if error:
        if case.unchanged and error["code"] != "no_changes":
            raise ValueError(f"unexpected control refusal: {case}")
        return dict(row, result="refused", error=error)

    output = tree_digest(after)
    result = "exact" if row["input_sha256"] == output else "changed"
    if case.unchanged and result != "exact":
        raise ValueError(f"unchanged control changed: {case}")
    return dict(row, result=result, output_sha256=output, observed=read(after, case))


def export_saved(binary, build, saved):
    source = combined(build)
    data = base64.b64decode((source / "configuration.cf.b64").read_bytes())
    expected = json.loads((source / "manifest.json").read_bytes())["configuration_cf"]
    if sha256(data).hexdigest() != expected["decoded_sha256"]:
        raise ValueError("saved CF digest mismatch")
    (saved / "base.cf").write_bytes(data)
    run(binary, saved, "cf", "export", "base.cf", "src", "--platform", build)
    return expected["decoded_sha256"]


def prepare_saved(binary, build, saved):
    saved_hash = export_saved(binary, build, saved)
    reference = combined(build) / "native"
    for case in cases():
        if case.operation == "saved_cf":
            compare_reference(case, read(saved / "src", case), read(reference, case))
    counts = {}
    for kind in ("Catalogs", "CommonModules"):
        paths = {file.name for file in (reference / kind).glob("*.xml")}
        exported = saved / "src" / kind
        if not paths or paths != {file.name for file in exported.glob("*.xml")}:
            raise ValueError(f"{build}: unexpected {kind} file list")
        for path in paths:
            if digest(reference / kind / path) != digest(exported / path):
                raise ValueError(f"{build}: independent XML mismatch for {kind}/{path}")
        counts[kind] = len(paths)
    return dict(saved_cf_sha256=saved_hash, matched_native_xml=counts)


def check_p0(profiles):
    """Check explicit edits and complete creations, separately from omission probes."""
    if Counter(p["build"] for p in profiles) != Counter(BUILDS):
        raise ValueError("P0 requires each of the three builds exactly once")
    counts = dict(catalog_update=0, module_update=0, comment_update=0,
                  cf_create=0, file_create=0, native_xml=0)
    failures = []
    reversed_edits = 0
    expected = Counter(cases())
    catalogs = {"8.3.27.2214": 74, "8.5.1.1150": 67, "8.5.1.1529": 79}
    for profile in profiles:
        build = profile["build"]
        reference = profile["independent"]["matched_native_xml"]
        if reference != {"Catalogs": catalogs[build], "CommonModules": 12}:
            raise ValueError(f"{build}: P0 native XML inventory changed")
        counts["native_xml"] += sum(reference.values())
        if not profile.get("comment_control"):
            raise ValueError(f"{build}: missing Comment control")
        rows = profile["cases"] + [profile["comment_control"]]
        observed = [Case(**{f.name: row[f.name] for f in fields(Case)}) for row in rows]
        actual = Counter(observed[:-1])
        if actual != expected:
            raise ValueError(f"{build}: missing {expected - actual}, extra {actual - expected}")
        if observed[-1] != COMMENT:
            raise ValueError(f"{build}: unexpected Comment control {observed[-1]}")
        for case, row in zip(observed, rows, strict=True):
            if case.new is None or case.unchanged:
                continue
            if case == COMMENT:
                group = "comment_update"
            elif case.operation == "new_cf":
                group = "cf_create"
            elif case.operation == "new_file":
                group = "file_create"
            else:
                group = "module_update" if case.field == CLIENT else "catalog_update"
            if row["result"] == "exact":
                counts[group] += 1
                if case.operation == "saved_cf":
                    reverse = row.get("reverse", {}).get("result", "missing")
                    if reverse == "exact":
                        reversed_edits += 1
                    else:
                        failures.append(f"{build}: {case}: reverse {reverse}")
            else:
                failures.append(f"{build}: {case}: {row['result']}")
    targets = dict(catalog_update=48, module_update=24, comment_update=3,
                   cf_create=33, file_create=33, native_xml=256)
    return dict(passed=not failures and counts == targets, counts=counts,
                targets=targets, saved_cf_reversals=reversed_edits, failures=failures)


def profile(binary, build, *, catalog=False, require_p0=False):
    with tempfile.TemporaryDirectory() as root:
        saved = Path(root)
        reference = prepare_saved(binary, build, saved)

        def measure(case, *, without_dump_info=False):
            with tempfile.TemporaryDirectory() as directory:
                work = Path(directory)
                row = observe(binary, work, build, case, saved, without_dump_info=without_dump_info)
                if (require_p0 and case.operation == "saved_cf" and case.new is not None
                        and not case.unchanged and row["result"] == "exact"):
                    row["reverse"] = reverse_saved(binary, work, build, case, row["prior_sha256"])
                return row

        rows = []
        for case in cases():
            if not rows or rows[-1]["operation"] != case.operation:
                print(build, "starting", case.operation, flush=True)
            rows.append(measure(case))
        resets = [measure(c) for c in reset_probes()]
        control, = (c for c in cases() if c.operation == "saved_cf" and c.unchanged)
        no_info = measure(control, without_dump_info=True)
        extra = {"comment_control": measure(COMMENT)} if require_p0 else {}
        catalog_rows = []
        if catalog:
            for case in catalog_presence():
                if not catalog_rows or catalog_rows[-1]["operation"] != case.operation:
                    print(build, "catalog", case.operation, flush=True)
                catalog_rows.append(measure(case))
    totals = {}
    for operation, original in PILOT.items():
        counts = Counter(r["result"] for r in rows if r["operation"] == operation)
        actual = [counts[k] for k in ("exact", "changed", "refused")]
        unchanged = sum(r["operation"] == operation and r["old"] == r["new"]
                        and r["old"] is not None and r.get("error", {}).get("code") == "no_changes"
                        for r in rows)
        totals[operation] = {"pilot": original, "measured": actual, "no_changes_controls": unchanged}
        print(build, operation, "pilot", original, "measured", actual, flush=True)
    if catalog:
        extra["catalog_presence"] = catalog_rows
    return dict(build=build, independent=reference, totals=totals, cases=rows,
                reset_probes=resets, control_without_dump_info=no_info, **extra)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--sha256", required=True, help="trusted executable digest")
    parser.add_argument("--build", choices=BUILDS)
    parser.add_argument("--catalog-presence", action="store_true", help="include #1475 controls")
    parser.add_argument("--require-p0", action="store_true",
                        help="check all explicit P0 controls on all three builds")
    args = parser.parse_args()
    if args.require_p0 and args.build:
        parser.error("--require-p0 requires all three builds, omit --build")
    if args.report.exists():
        parser.error("choose a new report path")
    binary = args.binary.resolve()
    if digest(binary) != args.sha256:
        parser.error("executable checksum mismatch")
    version = subprocess.check_output([binary, "--telemetry", "--version"], text=True).strip()
    if not version.startswith("ibcmd-rs "):
        parser.error("unexpected tool")
    fixture = check_identity(ROOT)
    builds = [args.build] if args.build else BUILDS
    report = dict(version=version, binary_sha256=args.sha256, fixtures=git(fixture, "rev-parse", "HEAD"),
                  profiles=[profile(binary, build, catalog=args.catalog_presence, require_p0=args.require_p0) for build in builds])
    if digest(binary) != args.sha256:
        raise ValueError("executable changed during measurement")
    if args.require_p0:
        try:
            report["p0"] = check_p0(report["profiles"])
        except ValueError as exc:
            report["p0"] = dict(passed=False, failures=[str(exc)])
    with args.report.open("x", encoding="utf-8") as output:
        json.dump(report, output, indent=2)
    if args.require_p0:
        print(json.dumps(report["p0"], indent=2))
        if not report["p0"]["passed"]:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
