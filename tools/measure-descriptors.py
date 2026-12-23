"""Measure the isolated descriptor test on macOS/Linux. See docs/descriptor-measurements.md."""

import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time

TEST = "mssql_dump::model_export::measurements::benchmark_descriptors"


def build():
    command = [
        "cargo", "test", "--locked", "--profile", "iter", "-p", "ibcmd-dump",
        "--lib", "--no-run", "--message-format=json",
    ]
    artifacts = map(json.loads, subprocess.check_output(command, text=True).splitlines())
    (binary,) = (a["executable"] for a in artifacts if a.get("executable")
                 and a["target"]["name"] == "ibcmd_dump")
    return binary


def sample(binary, platform, copies, workers):
    env = dict(os.environ, IBCMD_RS_WORKERS=str(workers), DESCRIPTOR_PLATFORM=platform,
               DESCRIPTOR_COPIES=str(copies))
    command = [binary, TEST, "--exact", "--ignored", "--nocapture"]
    with tempfile.TemporaryFile(mode="w+") as log:
        start = time.monotonic()
        with subprocess.Popen(command, env=env, stdout=log, stderr=log) as process:
            _, status, usage = os.wait4(process.pid, 0)
            process.returncode = os.waitstatus_to_exitcode(status)
        wall = time.monotonic() - start
        log.seek(0)
        text = log.read()
    matches = re.findall(r"descriptor_ms workers=(\d+) prepare=([\d.]+) index=([\d.]+) output=([\d.]+)", text)
    if process.returncode or len(matches) != 1 or int(matches[0][0]) != workers:
        raise RuntimeError(f"expected a successful sample with {workers} workers: {text}")
    rss = usage.ru_maxrss / (1024**2 if sys.platform == "darwin" else 1024)
    return [*map(float, matches[0][1:]), wall * 1000, (usage.ru_utime + usage.ru_stime) * 1000, rss]


def main():
    if sys.platform not in ("darwin", "linux"):
        sys.exit("wait4 measurements require macOS or Linux")
    binary = build()
    for path in (".", "tests/fixtures/1c-fixtures"):
        sha = subprocess.check_output(["git", "-C", path, "rev-parse", "HEAD"], text=True).strip()
        print(path, sha)
    print("iter platform copies workers prepare_ms index_ms output_ms wall_ms cpu_ms peak_MiB")
    for platform, copies in [("8.3.27.2214", 1), ("8.5.1.1529", 1), ("8.5.1.1529", 8)]:
        for workers in (1, 4):
            runs = [sample(binary, platform, copies, workers) for _ in range(3)]
            median = [round(statistics.median(col), 2) for col in zip(*runs)]
            print("median", platform, copies, workers, *median, flush=True)


if __name__ == "__main__":
    main()
