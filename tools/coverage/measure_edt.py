"""Measure complete lightweight trees. No platform tools, no native proof updates."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from collections import Counter
import gzip
import hashlib
import itertools
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from edt_matrix import ROOT, BUILDS, REGISTRY, model, check_domains
from model_trials import read_tree
from trial_catalog import (cases, mutations, eligible, asset_controls, resource_controls,
                           prerequisite, trial_trees)


def compare(expected, actual):
    extra_info = "ConfigDumpInfo.xml" not in expected and "ConfigDumpInfo.xml" in actual
    paths = set(expected) | set(actual)
    if extra_info:
        paths.remove("ConfigDumpInfo.xml")
    different = sorted(p for p in paths if expected.get(p) != actual.get(p))
    return dict(status="different" if different else "exact", paths=different,
                files=len(paths), generated_dump_info=extra_info)


def execute(args, build, route, tree):
    before = shutil.disk_usage(args.temp).free
    if before < 5 * 1024**3:
        raise RuntimeError("reserve below 5 GiB")
    with tempfile.TemporaryDirectory(prefix="edt-", dir=args.temp) as scratch:
        work = Path(scratch)
        source, out = work / "src", work / "out"
        for path, data in tree.items():
            dest = source / path
            if not dest.resolve().is_relative_to(source.resolve()):
                raise ValueError("unsafe relative input")
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
        if route in ("cf", "cfe"):
            options = ["--platform", build]
            if route == "cfe":
                base = ROOT / "tests/fixtures/1c-fixtures/coverage" / build / "extensions/restructuring/input/base"
                options.extend(["--base-source", base])
            archive = work / ("test." + route)
            commands = [("cf", "bootstrap", source, archive, *options),
                        ("cf", "export", archive, out, *options)]
        else:
            db = work / "db"
            db.mkdir()
            seed = ROOT / "tests/fixtures/file-infobase/empty.1CD.gz"
            (db/"1Cv8.1CD").write_bytes(gzip.decompress(seed.read_bytes()))
            commands = [("infobase", "config", op, "--db-path=" + str(db), "--platform", build, path)
                        for op, path in [("import", source), ("export", out)]]
        for command in commands:
            process = subprocess.run([args.exe, *command, "--no-prompt"], capture_output=True,
                                     env=dict(os.environ, TEMP=scratch, TMP=scratch, TMPDIR=scratch),
                                     timeout=120)
            if process.returncode:
                text = (process.stdout + process.stderr).decode(errors="replace")
                detail = text.replace(scratch, "<work>").replace(scratch.replace("\\", "\\\\"), "<work>")
                outcome = dict(status="refused", operation=command[1] if route != "file" else command[2],
                               detail=detail[-560:], code=process.returncode)
                break
        else:
            outcome = compare(tree, read_tree(out))
        size = sum(f.stat().st_size for f in work.rglob("*") if f.is_file())
    if work.exists():
        raise RuntimeError(f"scratch survived: {work}")
    return {**outcome, "cleanup": [scratch, size, before, shutil.disk_usage(args.temp).free, "removed"]}


def measure(args):
    rows = [json.loads(line) for line in REGISTRY.read_text(encoding="utf-8").splitlines()]
    failures = []
    with ThreadPoolExecutor(max_workers=args.workers) as pool, args.report.open("x", encoding="utf8") as report:
        def record(row):
            print(json.dumps(row, ensure_ascii=False), file=report, flush=True)

        record(dict(sha256=hashlib.sha256(args.exe.read_bytes()).hexdigest(), routes=args.routes,
                    group=args.group, controls_only=args.controls_only, only=args.only,
                    fields=args.fields, prefix=args.prefix,
                    registry=hashlib.sha256(REGISTRY.read_bytes()).hexdigest(), pairs=args.pairs))
        for build, edition in BUILDS.items():
            check_domains(rows, build)
            index, inventory = model(rows, build, edition)
            for route in args.routes:
                seeds = dict(trial_trees(build, args.group, route == "cfe"))
                available = seeds
                if args.only:
                    seeds = {k: seeds[k] for k in args.only}
                if args.prefix:
                    seeds = {k: v for k, v in seeds.items() if k.startswith(tuple(args.prefix))}
                if not seeds:
                    raise ValueError("selection contains no control")
                selected = seeds.copy()
                for name in selected:
                    if parent := prerequisite(name):
                        seeds[parent] = available[parent]
                def check(item):
                    spec, tree = item
                    return dict(build=build, route=route, **spec, **execute(args, build, route, tree))

                def batches(items):
                    while group := list(itertools.islice(items, args.workers * 3)):
                        yield from pool.map(check, group)

                confirmed, results, counts = set(), {}, Counter()
                for row in batches((dict(control=k), tree) for k, tree in seeds.items()):
                    name = row["control"]
                    results[name] = row
                    counts["control_" + row["status"]] += 1
                for name, row in results.items():
                    if parent := prerequisite(name):
                        row["prerequisite"] = parent
                    row["eligible"] = eligible(name, results)
                    if row["eligible"]:
                        confirmed.update(cases(seeds[name], index, edition)[0])
                    record(row)
                print(build, route, counts, flush=True)
                tested = set()
                if not args.controls_only:
                    for row in batches(mutations(selected, results, index, edition, args.pairs, args.fields)):
                        kind = "single_" if len(row["targets"]) == 1 else "pair_"
                        counts[kind + row["status"]] += 1
                        if row["status"] == "exact":
                            confirmed.update(row["targets"])
                            tested.add(tuple(row["targets"]))
                        record(row)
                record(dict(build=build, route=route, counts=counts, confirmed=sorted(confirmed),
                            missing=sorted(inventory - confirmed)))
                print(build, route, counts, len(confirmed), "/", len(inventory), flush=True)
                if args.strict:
                    if any(not key.endswith("_exact") for key in counts):
                        failures.append(f"{build}/{route}: {counts}")
                    if args.fields:
                        if len(selected) != 1:
                            raise ValueError("strict field selection requires exactly one control")
                        _, fields = cases(next(iter(selected.values())), index, edition)
                        gaps = missing_combinations(fields, args.fields, tested, args.pairs)
                        if gaps:
                            failures.append(f"{build}/{route}: missing {sorted(gaps)[:5]}")
    if failures:
        raise SystemExit("\n".join(failures))


def missing_combinations(fields, selected, tested, pairs):
    """The control and single changes cover every pair involving an original value."""
    required = set()
    for key in selected:
        if key not in fields or len(fields[key][3]) < 2:
            raise ValueError(f"missing scalar domain: {key}")
        _, _, old, values = fields[key]
        required.update((key + "=" + v,) for v in values if v != old)
    if pairs:
        required.update(tuple(sorted([a, b])) for (a,), (b,) in itertools.combinations(sorted(required), 2)
                        if a.split("=")[0] != b.split("=")[0])
    return required - tested


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--temp", type=Path, default=Path(tempfile.gettempdir()))
    parser.add_argument("--report", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=2, choices=range(1, 9))
    parser.add_argument("--routes", nargs="+", choices=["cf", "file", "cfe"], default=["cf", "file"])
    parser.add_argument("--only", nargs="+")
    parser.add_argument("--prefix", nargs="+")
    parser.add_argument("--fields", nargs="+")
    parser.add_argument("--controls-only", action="store_true")
    parser.add_argument("--group", choices=["regular", "typed", "forms", "assets", "probes", "resources"], default="regular")
    parser.add_argument("--pairs", action="store_true")
    parser.add_argument("--strict", action="store_true", help="fail on refusals, differences or missing selected pairs")
    args = parser.parse_args()
    args.exe = args.exe.resolve(strict=True)
    args.temp = args.temp.resolve(strict=True)
    if args.exe.name.lower() not in {"ibcmd-rs", "ibcmd-rs.exe"}:
        parser.error("use the ibcmd-rs executable")
    if args.controls_only and (args.fields or args.pairs):
        parser.error("controls only excludes fields and pairs")
    if args.pairs and not args.fields:
        parser.error("select the fields to exercise together")
    measure(args)
