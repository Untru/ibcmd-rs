"""Measure one descriptor test process, excluding the build and the parent."""

import math
import os
import subprocess
import sys
import tempfile
import threading
import time


if sys.platform == "win32":
    import ctypes as ct
    from ctypes import wintypes

    class _MemoryCounters(ct.Structure):
        # PROCESS_MEMORY_COUNTERS, including its remaining seven SIZE_T members.
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                    ("PeakWorkingSetSize", ct.c_size_t), ("remaining", ct.c_size_t * 7)]

    _kernel = ct.WinDLL("kernel32", use_last_error=True)

    def _windows_usage(process):
        # Popen retains the original process handle through wait(). Reopening
        # by PID after exit would race with process teardown.
        handle = wintypes.HANDLE(process._handle)
        memory = _MemoryCounters(ct.sizeof(_MemoryCounters))
        if not _kernel.K32GetProcessMemoryInfo(handle, ct.byref(memory), memory.cb):
            raise ct.WinError(ct.get_last_error())
        # FILETIME is a little-endian pair of DWORDs in 100 ns units.
        start, end, kernel, user = (ct.c_uint64() for _ in range(4))
        if not _kernel.GetProcessTimes(handle, ct.byref(start), ct.byref(end),
                                       ct.byref(kernel), ct.byref(user)):
            raise ct.WinError(ct.get_last_error())
        return (kernel.value + user.value) / 10_000, memory.PeakWorkingSetSize / 1024**2


def _wait(process):
    if sys.platform == "win32":
        process.wait()
        return _windows_usage(process)
    _, status, usage = os.wait4(process.pid, 0)
    process.returncode = os.waitstatus_to_exitcode(status)
    cpu_ms = (usage.ru_utime + usage.ru_stime) * 1000
    peak_mib = usage.ru_maxrss / (1024**2 if sys.platform == "darwin" else 1024)
    return cpu_ms, peak_mib


def run(command, env):
    """Return merged output, wall ms, process CPU ms and peak resident MiB."""
    if sys.platform not in ("win32", "linux", "darwin"):
        raise RuntimeError(f"unsupported process accounting on {sys.platform}")
    # A pipe can fill before the child exits. wait4 must reap it directly.
    try:
        with tempfile.TemporaryFile(mode="w+", encoding="utf-8") as log:
            start = time.monotonic()
            with subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT) as process:
                cpu, peak = _wait(process)
                wall = (time.monotonic() - start) * 1000
            log.seek(0)
            text = log.read()
    except (OSError, UnicodeError) as exc:
        raise RuntimeError(f"cannot measure descriptor process: {exc}") from exc
    if process.returncode:
        raise RuntimeError(f"descriptor process exited with {process.returncode}: {text}")
    if not (0 < wall < math.inf and 0 <= cpu < math.inf and 0 < peak < math.inf):
        raise RuntimeError(f"invalid process measurements: {wall=}, {cpu=}, {peak=}")
    return text, wall, cpu, peak


_PHASE_TIMEOUT = 300  # Also bound a child waiting for an ACK without a marker.


def phase_peaks(command, env, copies):
    """Run the Windows diagnostic separately. Return cumulative peaks at the
    ends of prepare, index and output in the final copy, not phase deltas.
    """
    if sys.platform != "win32" or copies < 1:
        raise RuntimeError("phase peaks require Windows and at least one copy")
    expected = ("prepare", "index", "output", "idle") * copies
    peaks = []
    lines = []
    try:
        with subprocess.Popen(command, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT) as process:
            timed_out = False

            def expire():
                nonlocal timed_out
                timed_out = True
                process.kill()

            timer = threading.Timer(_PHASE_TIMEOUT, expire)
            timer.start()
            try:
                for raw in process.stdout:
                    line = raw.decode("utf-8")
                    lines.append(line)
                    marker = line.rstrip("\r\n")
                    if not marker.startswith("descriptor_phase"):
                        continue
                    if len(peaks) == len(expected):
                        raise RuntimeError(f"unexpected extra phase: {marker}")
                    phase = expected[len(peaks)]
                    if marker != f"descriptor_phase {phase}":
                        raise RuntimeError(f"expected phase {phase}, got {marker}")
                    _, peak = _windows_usage(process)
                    if not 0 < peak < math.inf:
                        raise RuntimeError(f"invalid peak memory: {peak}")
                    peaks.append(peak)
                    process.stdin.write(b"ok\n")
                    process.stdin.flush()
                process.wait()
            finally:
                timer.cancel()
                timer.join()
                if process.poll() is None:
                    process.kill()
                    process.wait()
    except (OSError, UnicodeError) as exc:
        raise RuntimeError(f"cannot measure descriptor phases: {exc}") from exc
    text = "".join(lines)
    if timed_out:
        raise RuntimeError(f"descriptor phases timed out: {text}")
    if process.returncode:
        raise RuntimeError(f"descriptor phases exited with {process.returncode}: {text}")
    if len(peaks) != len(expected):
        raise RuntimeError(f"incomplete descriptor phases: {len(peaks)}/{len(expected)}: {text}")
    return text, peaks[-3:]
