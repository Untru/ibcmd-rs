"""Inventory the 49 pinned generator kinds against saved combined read expectations."""
import argparse
from collections import Counter, defaultdict
import csv
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess

from fixture_paths import ROOT, SUBMODULE, fixture_root
from property_pilot import BUILDS

XDTO = "9d5f43155527ef746134f2b0602a38e510ca5c8b"
CONTROLS = "136dfa84889f543daa53fb476711f31a7499e8d456eb656083af343848645e0c"
GROUPS = dict(positive_versioned=22, positive_unknown=7, refused=10,
              incomplete_versioned=1, incomplete_unknown=9)
TEST = "coverage_corpus::coverage_sets_hold_their_baseline"
PROBES = {
    "Report": dict(field="SettingsStorage", cases=["empty", "bound", "dangling"]),
    "AccountingRegister": dict(dependencies=["ChartOfAccounts", "Resource", "Document.RegisterRecords"],
                               cases=["linked", "no_chart_link", "no_recorder_link", "no_resource"]),
}


def git(repo, *args):
    return subprocess.check_output(["git", "--no-lazy-fetch", "-C", repo, *args])


def source_group(observation):
    source = observation.get("source")
    build = source.get("platform_version") if isinstance(source, dict) else None
    if not re.fullmatch(r"\d+\.\d+\.\d+\.\d+", build or ""):
        build = None
    if observation["authoritative"]:
        return ("positive_versioned" if build else "positive_unknown"), build
    if observation.get("refused"):
        return "refused", build
    return ("incomplete_versioned" if build else "incomplete_unknown"), build


def verify_source(repo, controls):
    prefix = XDTO + ":data/defaults/kinds"
    entries = {}
    for line in git(repo, "ls-tree", prefix).decode().splitlines():
        info, path = line.split("\t")
        if path.endswith(".json"):
            entries[path[:-5]] = info.split()[-1]
    if entries != {row["owner"]: row["blob"] for row in controls}:
        raise ValueError("generator kind inventory differs")
    for row in controls:
        owner = row["owner"]
        obj = json.loads(git(repo, "show", f"{prefix}/{owner}.json"))
        if (obj["kind"] != owner or obj.get("collection") != row["collection"]
                or source_group(obj) != (row["group"], row["source_build"])):
            raise ValueError(f"{owner}: generator classification differs")


def inventory():
    text = Path(__file__).with_name("kind_controls.tsv").read_text(encoding="utf-8")
    if sha256(text.encode()).hexdigest() != CONTROLS:
        raise ValueError("pinned kind inventory changed")
    rows = list(csv.DictReader(text.splitlines(), delimiter="\t"))
    if len({r["owner"] for r in rows}) != 49 or Counter(r["group"] for r in rows) != GROUPS:
        raise ValueError("invalid kind inventory")
    return [{k: None if v == "-" else v for k, v in row.items()} for row in rows]


def profile(build, controls, manifest, baseline):
    evidence = manifest["evidence"]
    if (evidence["platform_version"] != build or evidence["status"] != "platform_proven"
            or evidence["source_version"] != ("2.20" if build.startswith("8.3.") else "2.21")):
        raise ValueError(f"{build}: unproven reference")
    equal = set(baseline["equal"])
    variants, paths = set(), set()
    examples = defaultdict(list)
    for variant in manifest["variants"]:
        if variant["status"] != "platform_proven":
            continue
        key = variant["name"]
        if key in variants:
            raise ValueError(f"{build}: duplicate variant {key}")
        variants.add(key)
        for item in variant["files"]:
            path = item["path"]
            if path in paths:
                raise ValueError(f"{build}: duplicate path {path}")
            paths.add(path)
            if key not in equal:
                continue
            if path == "Configuration.xml":
                folder = None
            elif path.count("/") == 1 and path.endswith(".xml"):
                folder = path.split("/")[0]
            else:
                continue
            examples[folder].append((path, key, item["sha256"]))
    if len(equal) != len(baseline["equal"]) or equal - variants:
        raise ValueError(f"{build}: duplicate or unproven baseline variant")

    rows = []
    for control in controls:
        owner = control["owner"]
        candidates = examples[control["collection"]]
        # Individual members are not independently attested edit cases.
        preferred = "CovTemplate_Bk.xml" if owner == "AccountingRegister" else "CovTemplate.xml"
        example = min(candidates, key=lambda c: (not c[0].endswith("/" + preferred), c), default=None)
        path, variant, digest = example or (None, None, None)
        rows.append(dict(owner=owner, group=control["group"], source_build=control["source_build"],
                         field=None, operation="read", requested_file=path,
                         variant=variant, examples=len(candidates), test=TEST,
                         reference=digest, observed=None, first_difference=None,
                         result="not_run" if example else "no_reference",
                         missing_witnesses=["create", "change", "omit"]))
    totals = defaultdict(lambda: defaultdict(Counter))
    for row in rows:
        for group in ("all", row["group"], row["owner"]):
            counts = totals[group][row["operation"]]
            counts["total"] += 1
            counts[row["result"]] += 1
    return dict(build=build, xml=evidence["source_version"], cases=rows, totals=totals,
                outside=sorted(variants - equal),
                summary=dict(kinds=len(rows), with_reference=sum(r["examples"] > 0 for r in rows),
                            equal_variants=len(equal), proven_variants=len(variants)))


def report(corpus, xdto=None):
    controls = inventory()
    if xdto is not None:
        verify_source(xdto, controls)
    revision = git(ROOT, "rev-parse", "HEAD").decode().strip()
    link = git(ROOT, "rev-parse", revision + ":" + SUBMODULE).decode().strip()
    profiles = []
    for build in BUILDS:
        folder = f"coverage/{build}/combined"
        manifest = json.loads(git(corpus, "show", f"{link}:{folder}/manifest.json"))
        baseline = json.loads(git(ROOT, "show", f"{revision}:tests/fixtures/{folder}/baseline.json"))
        profiles.append(profile(build, controls, manifest, baseline))
    return dict(revision=revision, xdto=XDTO, xdto_verified=xdto is not None,
                fixtures=link, groups=GROUPS,
                inventory=controls, profiles=profiles, pending_controls=PROBES)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--corpus", type=Path, default=fixture_root(), help="local 1c-fixtures Git repository")
    parser.add_argument("--xdto", type=Path, help="also verify pinned observations in a local XDTO_generator clone")
    args = parser.parse_args()
    data = report(args.corpus, args.xdto)
    with args.output.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(data, stream, indent=2, sort_keys=True)
        stream.write("\n")
    for item in data["profiles"]:
        totals = item["summary"]
        print(item["build"], f"{totals['with_reference']}/{totals['kinds']} kinds with read references")


if __name__ == "__main__":
    main()
