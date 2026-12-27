"""Render one db_acceptance.py JSON report as public Markdown on stdout."""
import argparse
from collections import Counter
from dataclasses import asdict
import json
from pathlib import Path
import re

import db_acceptance as driver
import property_map
import property_pilot as pilot


CASES = [asdict(case) for case in driver.cases()] + [driver.EXTENSION]
GROUPS = [(build, engine) for build in pilot.BUILDS for engine in driver.ENGINES]
RESULTS = ("exact", "refused", "unchecked", "failed")
PUBLIC_TREE_PATCH_REASONS = (
    "SQL import: tree patch",
    "SQL import: tree patch: round-trip mismatch in Catalogs/CovTemplate.xml",
)
DELTAS = ("missing", "changed", "extra")
STAGES = ("initial", "staged", "active", "repeat", "after_refusal", "extension", "base-result")
P0 = ("catalog_update", "module_update", "comment_update", "cf_create", "file_create", "native_xml")


def number(value):
    driver.require(type(value) is int and value >= 0, "expected a count")
    return value


def status(data):
    driver.require(type(data["passed"]) is bool, "missing driver status")
    return "true" if data["passed"] else "false"


def digest(value):
    if value is None:
        return "absent"
    driver.require(re.fullmatch("[0-9a-f]{64}", value), "invalid digest")
    return f"`{value}`"


def validated_rows(group):
    build, engine = group["build"], group["engine"]
    seen = set()
    for row in group["rows"]:
        args = row["replay"]
        index = int(args[-1])
        replay = ["--build", build, "--engine", engine, "--case", str(index)]
        driver.require(args == replay and 0 <= index < len(CASES) and index not in seen
                       and row["case"] == CASES[index] and row["result"] in RESULTS
                       and (row["build"], row["engine"]) == (build, engine), "invalid case")
        seen.add(index)
        yield row, " ".join(replay)


def summarize(group):
    counts = Counter()
    exports = Counter()
    first = issue = info = None
    for row, replay in validated_rows(group):
        result = row["result"]
        counts[result] += 1
        if not issue and result in ("failed", "unchecked"):
            issue = f"{result} · `{replay}`"
            if result == "unchecked" and group["engine"] == "PostgreSQL":
                for label in PUBLIC_TREE_PATCH_REASONS:
                    if row.get("reason") == label:
                        issue += f" · `{label}`"
        for stage, delta in row["exports"].items():
            driver.require(stage in STAGES, "unknown export")
            exports[stage] += 1
            exports.update({key: number(delta[key]) for key in DELTAS})
            left, right = delta["config_dump_info"]
            if left == right:
                exports["absent" if left is None else "same"] += 1
            elif left is None:
                exports["added"] += 1
            elif right is None:
                exports["removed"] += 1
            else:
                exports["different"] += 1
            if info is None and left != right:
                info = (f"{stage} · ConfigDumpInfo.xml · expected {digest(left)} · "
                        f"actual {digest(right)} · `{replay}`")
            if first is None and delta["first"] is not None:
                # An unexpected export name may contain a private path or Markdown.
                name = delta["first"]
                public = ("Configuration.xml", pilot.MODULE, pilot.CATALOG, pilot.ZERO)
                label = f"`{name}`" if name in public else "other file (name withheld)"
                first = (f"{stage} · {label} · expected {digest(delta['expected'])} · "
                         f"actual {digest(delta['actual'])} · `{replay}`")
    driver.require(dict(counts) == group["counts"], "counts disagree with rows")
    return counts, exports, first or issue or info


def line(*cells):
    return "| " + " | ".join(map(str, cells)) + " |"


def render(report):
    groups = {}
    for group in report["profiles"]:
        key = group["build"], group["engine"]
        driver.require(key in GROUPS and key not in groups, "unexpected profile")
        groups[key] = summarize(group)

    rows, exports, stages, first = [], [], [], []
    total = 0
    for build, engine in GROUPS:
        counts, diffs, issue = groups.get((build, engine), (Counter(), Counter(), None))
        total += counts.total()
        rows.append(line(build, engine, *(counts[k] for k in RESULTS), len(CASES) - counts.total()))
        stages.append(line(build, engine, *(diffs[k] for k in STAGES)))
        exports.append(line(build, engine, *(diffs[k] for k in DELTAS),
                            *(diffs[k] for k in ("same", "absent", "added", "removed", "different"))))
        if issue:
            first.append(f"- {build} · {engine} · {issue}")

    size = len(GROUPS) * len(CASES)
    driver.require(not report["passed"] or total == size, "partial matrix marked as passed")
    coverage = "complete" if total == size else "partial"
    out = ["# Database acceptance", "", f"Driver passed = `{status(report)}`. "
           f"Matrix coverage is {coverage} ({total}/{size} rows).", "",
           "## Database cases", "", line("Build", "Engine", *RESULTS, "not run"),
           line(*(["---"] * 7)), *rows, "",
           "## Export comparisons", "",
           "File counts accumulate across readbacks. The last five columns count "
           "ConfigDumpInfo.xml comparisons separately.", "",
           line("Build", "Engine", *DELTAS, "same", "both absent", "added", "removed", "different"),
           line(*(["---"] * 10)), *exports, "",
           "## Compared exports by stage", "",
           "Each count includes matching and differing trees. Zero means no comparison was recorded. "
           "An initial readback alone cannot verify a later write or refusal.", "",
           line("Build", "Engine", *STAGES), line(*(["---"] * (2 + len(STAGES)))), *stages, "",
           "## First difference per group", "",
           "Source differences take priority over failed or unchecked cases, then dump information. "
           "Append the filters to the driver arguments in the verified lab.", "",
           *(first or ["No differences or unsuccessful cases recorded."]), ""]
    pilot_result = report["p0"]
    out += ["## P0 controls", "", f"P0 passed = `{status(pilot_result)}`.", ""]
    if "counts" in pilot_result:
        out += [line("Control", "Measured", "Target"), line("---", "---", "---")]
        for key in P0:
            out.append(line(key, number(pilot_result["counts"][key]),
                            number(pilot_result["targets"][key])))
        out += ["", f"Exact saved CF reversals = {number(pilot_result['saved_cf_reversals'])}."]
    else:
        out.append("No P0 counts supplied.")
    return "\n".join(out)


def source_counts():
    # The kind map arrives with #1476. Keep ordinary lab reports usable
    # independently of that tool and of an initialized fixture submodule.
    import kind_map

    fields = property_map.historical_inventory(property_map.inventory())
    kinds = kind_map.report(pilot.fixture_root())
    rows = []
    for build, profile in zip(pilot.BUILDS, kinds["profiles"], strict=True):
        driver.require(profile["build"] == build, "unexpected kind profile")
        controls = property_map.controls(build, fields)
        references = profile["summary"]["with_reference"]
        rows.append((build, sum(map(len, controls.values())), references,
                     profile["summary"]["kinds"] - references))
    return rows


def source_maps(report):
    revision = report["revision"]
    driver.require(report["end_verified"] is True and re.fullmatch("[0-9a-f]{40}", revision),
                   "unverified source revision")
    identity = driver.source_identity(revision, None, True)
    driver.require(report["source"] == identity and report["fixtures"] == identity["gitlink_head"],
                   "source map revision mismatch")
    cli = digest(report["binary_sha256"])
    driver.require(cli != "absent", "missing CLI digest")
    counts = source_counts()
    driver.require(driver.source_identity(revision, None, True) == identity, "source map drift")

    fields = property_map.HISTORY["fields"]
    pilot_fields = property_map.PILOT
    owners = {owner for owner, _ in pilot_fields}
    kinds = counts[0][2] + counts[0][3]
    out = ["## Source inventory and database scope", "",
           f"Project `{revision}` · fixtures `{report['fixtures']}` · CLI SHA-256 {cli}", "",
           "Historical field controls and XML references describe available inputs. "
           "They provide no database or round-trip verdict.", "",
           line("Build", "Fields", "XML scalars", "Kinds", "Read references (not run)", "No reference"),
           line(*(["---"] * 6))]
    for build, scalars, references, missing in counts:
        out.append(line(build, fields, scalars, kinds, references, missing))

    # Case definitions, not observed results, determine the full denominator.
    by_name = {name: owner for owner, name in pilot_fields}
    planned = Counter(case["field"] for case in CASES if case != driver.EXTENSION
                      and case["field"] != pilot.COMMENT.field)
    driver.require(set(planned) == set(by_name) and len(by_name) == len(pilot_fields),
                   "database pilot fields changed")
    outcomes = {field: Counter() for field in planned}
    for group in report["profiles"]:
        for row, _ in validated_rows(group):
            case = row["case"]
            if case != driver.EXTENSION and case["field"] in outcomes:
                outcomes[case["field"]][row["result"]] += 1

    out += ["", f"The historical map covers {property_map.HISTORY['classes']} owner classes. "
            f"The database pilot directly targets {len(pilot_fields)} fields on {len(owners)} kinds. "
            f"{fields - len(pilot_fields)} fields and {kinds - len(owners)} kinds have no direct "
            "pilot case. Comment and CovCombined remain separate matrix controls.", "",
            line("Owner", "Field", *RESULTS, "not run"), line(*(["---"] * 7))]
    for owner, field in sorted(pilot_fields):
        measured = outcomes[field]
        remaining = planned[field] * len(GROUPS) - measured.total()
        out.append(line(owner, field, *(measured[k] for k in RESULTS), remaining))
    return "\n".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--source-maps", action="store_true",
                        help="include same-revision field and kind inventories")
    args = parser.parse_args()
    try:
        report = json.loads(args.report.read_bytes())
        text = render(report)
        if args.source_maps:
            text += "\n\n" + source_maps(report)
        print(text)
    except ModuleNotFoundError:
        parser.error("source maps require the field and kind tools on the same project revision")
    except (OSError, KeyError, ValueError, IndexError, TypeError, AttributeError):
        parser.error("cannot read a valid database acceptance report")


if __name__ == "__main__":
    main()
