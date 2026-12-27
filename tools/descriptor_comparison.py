"""Offline comparison of two D1 descriptor reports. No cargo or database access."""

import math
import re
from statistics import median

BASELINE = "345961e33b2f00bce59aa24e93823a5b18fdca43"
# Test-only observer applied to D1, with the same archive buffer lifetime.
D1_HARNESS = "ddae9eb4c6c35065969406fd565a5ea3d51241e11b6715a0b90be810db1a8e6c"
D1_MODEL = "83a14cf861571e17559d18bcb714ff731772d78495c404594ef337ef7fc1b476"
CASES = (("8.3.27.2214", 1), ("8.5.1.1529", 1), ("8.5.1.1529", 8))
WORKERS = (1, 4)
INCREMENTAL = tuple("mssql_dump::model_export::tests::" + name for name in (
    "incremental_catalog_reuses_the_tree_read_for_ownership",
    "incremental_interface_reuses_preflight_xml_before_selection",
    "incremental_publication_preserves_the_subsystem_child_count_error",
    "incremental_publication_rejects_a_sibling_claimed_as_a_nested_child",
    "incremental_subsystems_reuse_ownership_trees_before_selection",
    "incremental_tuple_descriptors_render_without_decoding_again",
    "scheduled_job_resolves_a_module_stored_after_it",
))
STAGES = ("prepare", "index", "output")
TIMES = tuple(f"{s}_ms" for s in STAGES) + ("projection_ms", "wall_ms", "cpu_ms", "peak_MiB")
PHASE_CPU = tuple(f"{s}_cpu_ms" for s in STAGES)
PHASE_PEAK = tuple(f"{s}_peak_MiB" for s in STAGES)


def check(condition, message):
    if not condition:
        raise ValueError(message)


def medians(samples, windows):
    check(len(samples) >= 3, "D1 needs at least three repetitions")
    keys = TIMES + (PHASE_CPU + PHASE_PEAK if windows else ())
    result = {}
    for key in keys:
        values = [s[key] for s in samples]
        check(all(type(v) in (int, float) and math.isfinite(v) and v > 0 for v in values),
              f"invalid or unavailable {key}: {values}")
        result[key] = median(values)
    return result


def observation(row, final):
    """The Rust harness first checks exact ID sets and one decode per ID."""
    groups = row["groups"]
    total = row["descriptors"]
    check(total > 0 and row["archive"] == total + row["outside_descriptors"]
          and row["archive"] >= row["texts"] >= total, "inconsistent descriptor totals")
    check(sum(g["rows"] for g in groups) == total, "missing descriptor group")
    check(len({(g["kind"], g["state"]) for g in groups}) == len(groups), "duplicate group")
    for g in groups:
        label = f'{row["platform"]}/{g["kind"]}/{g["state"]}'
        check(g["rows"] > 0 and g["stored"] == g["decodes"] == g["files"] == g["rows"],
              f"{label}: inconsistent parse/decode/file counts")
        if final:
            # The IR counter records typed StoredField values before projection.
            # D1's Indexed and Deferred instead count work left to resolve.
            check(g["state"] in {"Ir", "Xml", "Configuration"}
                  and (g["state"] == "Ir" or g["fields"] == 0)
                  and g["normalized"] == g["upgraded"] == 0,
                  f"{label}: unresolved state, captured fields or repeated parse")
    for key in ("inventory_sha256", "xml_sha256"):
        check(re.fullmatch("[0-9a-f]{64}", row[key]), f"invalid {key}")
    return total, row["inventory_sha256"], row["xml_sha256"]


def index(report, final):
    seen = {}
    observed = {}
    metrics = {}
    for case in report["cases"]:
        key = case["platform"], case["copies"], case["workers"]
        platform, copies, workers = key
        check((platform, copies) in CASES and workers in WORKERS and key not in metrics,
              f"duplicate or unexpected measurement {key}")
        metrics[key] = medians(case["samples"], report["environment"]["os"] == "win32")
        if copies == 1:
            row = case["observation"]
            check((row["platform"], row["workers"]) == (platform, workers),
                  f"wrong observation for {key}")
            digest = observation(row, final)
            check(seen.setdefault(platform, digest) == digest, f"worker-dependent output {key}")
            check(observed.setdefault(platform, row["groups"]) == row["groups"],
                  f"worker-dependent counts {key}")
    check(len(metrics) == len(CASES) * len(WORKERS), "missing measurement")
    return seen, metrics


def link_database(candidate, database):
    """Link the database tool's own verdict, without reinterpreting its rows."""
    for key in ("revision", "fixtures"):
        check(candidate[key] == database[key], f"different database {key}")
    check(database["passed"] is True and database.get("end_verified") is True,
          "database acceptance incomplete")
    source = database["source"]
    check(source["clean"] is True and source["revision"] == candidate["revision"],
          "unverified database checkout")
    for key in ("gitlink_head", "gitlink_index", "corpus_head"):
        check(source[key] == candidate["fixtures"], f"different database {key}")
    binaries = dict(test_sha256=candidate.get("binary_sha256"), cli_sha256=database.get("binary_sha256"))
    for key, value in binaries.items():
        check(isinstance(value, str) and re.fullmatch("[0-9a-f]{64}", value), f"invalid {key}")
    return binaries


def compare(before, after):
    check(before["revision"] == BASELINE, "expected the D1 reference revision")
    check(re.fullmatch("[0-9a-f]{40}", after["revision"]) and after["revision"] != BASELINE,
          "candidate must be a separate revision")
    check(before["harness_sha256"] == D1_HARNESS and before["model_sha256"] == D1_MODEL,
          "unexpected D1 harness")
    for key in ("harness_sha256", "model_sha256"):
        check(re.fullmatch("[0-9a-f]{64}", after[key]), f"invalid candidate {key}")
    for key in ("fixtures", "environment"):
        check(before[key] == after[key], f"incompatible {key}")
    check(re.fullmatch("[0-9a-f]{40}", after["fixtures"]), "missing fixture pin")
    env = after["environment"]
    check(env["profile"] == "iter" and env["os"] in ("win32", "linux", "darwin")
          and env["machine"] and env["rustc"] and env["build_flags"], "missing build provenance")
    check(after.get("incremental") == {str(w): list(INCREMENTAL) for w in WORKERS},
          "missing or inconsistent incremental checks")
    old, base = index(before, False)
    new, current = index(after, True)
    check(old == new, "different inventory, paths or XML between revisions")
    changes = []
    for key, values in sorted(current.items()):
        platform, copies, workers = key
        changes.append(dict(platform=platform, copies=copies, workers=workers,
                            baseline=base[key], candidate=values,
                            delta_percent={k: round(100 * (v / base[key][k] - 1), 2)
                                           for k, v in values.items()}))
    return dict(baseline=before["revision"], candidate=after["revision"],
                fixtures=after["fixtures"], incremental=after["incremental"], cases=changes)
