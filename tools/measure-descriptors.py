"""Reproduce D1 with a pinned checkout. See docs/descriptor-measurements.md."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys

from descriptor_comparison import (BASELINE, CASES, D1_HARNESS, D1_MODEL, INCREMENTAL,
                                   PHASE_CPU, PHASE_PEAK, TIMES, WORKERS, check, compare, medians)
from descriptor_process import phase_peaks, run

TEST = "mssql_dump::model_export::measurements::benchmark_descriptors"
FIXTURES = "tests/fixtures/1c-fixtures"
MODEL = "crates/ibcmd-dump/src/mssql_dump/model_export.rs"
HARNESS = "crates/ibcmd-dump/src/mssql_dump/model_export/measurements.rs"


def output(*command):
    return subprocess.check_output(command, text=True).strip()


def build():
    command = [
        "cargo", "test", "--locked", "--profile", "iter", "-p", "ibcmd-dump",
        "--lib", "--no-run", "--message-format=json",
    ]
    artifacts = map(json.loads, output(*command).splitlines())
    (binary,) = (a["executable"] for a in artifacts if a.get("executable")
                 and a["target"]["name"] == "ibcmd_dump")
    return [binary, TEST, "--exact", "--ignored", "--nocapture"]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def provenance():
    revision = output("git", "rev-parse", "HEAD")
    fixtures = output("git", "-C", FIXTURES, "rev-parse", "HEAD")
    check(output("git", "rev-parse", f"HEAD:{FIXTURES}") == fixtures, "fixture checkout differs from pin")
    check(not output("git", "-C", FIXTURES, "status", "--porcelain"), "dirty fixtures")
    # A historical checkout may need the test-only observation patch.
    changes = output("git", "diff", "--name-only", "HEAD", "--").splitlines()
    changes += output("git", "ls-files", "--others", "--exclude-standard").splitlines()
    harness = digest(Path(HARNESS).read_bytes().replace(b"\r\n", b"\n"))
    model = digest(Path(MODEL).read_bytes().replace(b"\r\n", b"\n"))
    check(not changes or (revision == BASELINE and sorted(changes) == [MODEL, HARNESS]),
          f"uncommitted benchmark inputs: {changes}")
    if revision == BASELINE:
        check((harness, model) == (D1_HARNESS, D1_MODEL), "apply the documented test-only D1 harness")
    flags = {k: v for k, v in os.environ.items()
             if k.startswith("CARGO_PROFILE_") or k in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS",
                                                        "CARGO_BUILD_TARGET")}
    machine = [platform.node(), platform.machine(), platform.processor(), os.cpu_count()]
    environment = dict(os=sys.platform, machine=digest(json.dumps(machine).encode()),
                       rustc=output("rustc", "-Vv"), profile="iter",
                       build_flags=digest(json.dumps(flags, sort_keys=True).encode()))
    return dict(revision=revision, fixtures=fixtures, environment=environment,
                harness_sha256=harness, model_sha256=model)


def checked_output(text, workers):
    check("test result: ok. 1 passed; 0 failed" in text, "benchmark test did not run successfully")
    times = re.findall(r"descriptor_ms workers=(\d+) prepare=([\d.]+) index=([\d.]+) output=([\d.]+) projection=([\d.]+)", text)
    check(len(times) == 1 and int(times[0][0]) == workers, f"expected one sample with {workers} workers")
    return list(map(float, times[0][1:]))


def sample(command, env, workers, copies, detailed):
    text, wall, cpu, peak = run(command, env)
    result = dict(zip(TIMES, [*checked_output(text, workers), wall, cpu, peak]))
    if detailed and sys.platform == "win32":
        # Pause on each marker in a separate process. The wait for the parent
        # must never enter either wall time or the ordinary process CPU sample.
        text, peaks = phase_peaks(command, dict(env, DESCRIPTOR_PHASES="1", DESCRIPTOR_ACK="1"), copies)
        checked_output(text, workers)
        values = re.findall(r"descriptor_cpu_ms prepare=(\d+) index=(\d+) output=(\d+)", text)
        check(len(values) == 1, "phase CPU missing or below timer resolution")
        result.update(zip(PHASE_CPU, map(int, values[0])))
        result.update(zip(PHASE_PEAK, peaks))
    return result


def incremental(binary, workers):
    # libtest exits successfully even when a requested test is missing.
    command = [binary, "--exact", "--test-threads=1", *INCREMENTAL]
    text, *_ = run(command, dict(os.environ, IBCMD_RS_WORKERS=str(workers)))
    passed = sorted(re.findall(r"^test (\S+) \.\.\. ok$", text, re.M))
    check(passed == list(INCREMENTAL), f"incomplete incremental checks ({workers} workers): {passed}")
    return passed


def measure(detailed):
    report = provenance()
    command = build()
    report["cases"] = []
    if not detailed:
        print(".", report["revision"])
        print(FIXTURES, report["fixtures"])
        print("iter platform copies workers", *TIMES)
    for target, copies in CASES:
        for workers in WORKERS:
            env = dict(os.environ, IBCMD_RS_WORKERS=str(workers), DESCRIPTOR_PLATFORM=target,
                       DESCRIPTOR_COPIES=str(copies))
            for key in ("DESCRIPTOR_PHASES", "DESCRIPTOR_ACK", "DESCRIPTOR_OBSERVE"):
                env.pop(key, None)
            case = dict(platform=target, copies=copies, workers=workers)
            if detailed and copies == 1:
                text, *_ = run(command, dict(env, DESCRIPTOR_OBSERVE="1"))
                checked_output(text, workers)
                (payload,) = re.findall(r"descriptor_observation (.+)", text)
                case["observation"] = json.loads(payload)
            samples = [sample(command, env, workers, copies, detailed) for _ in range(3)]
            summary = medians(samples, detailed and sys.platform == "win32")
            case.update(samples=samples, medians=summary)
            report["cases"].append(case)
            if not detailed:
                print("median", target, copies, workers, *(round(summary[k], 2) for k in TIMES), flush=True)
    if detailed and report["revision"] != BASELINE:
        report["incremental"] = {str(w): incremental(command[0], w) for w in WORKERS}
    check(provenance() == {k: v for k, v in report.items() if k not in ("cases", "incremental")},
          "inputs changed during the benchmark")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--json", action="store_true", help="collect raw samples and descriptor observations")
    mode.add_argument("--compare", nargs=2, type=Path, metavar=("D1", "CANDIDATE"))
    args = parser.parse_args()
    try:
        if args.compare:
            report = compare(*(json.loads(path.read_text(encoding="utf-8-sig")) for path in args.compare))
        else:
            report = measure(args.json)
        if args.compare or args.json:
            print(json.dumps(report, indent=2, allow_nan=False))
    except (OSError, KeyError, TypeError, ValueError, RuntimeError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"D1: {exc}\n")


if __name__ == "__main__":
    main()
