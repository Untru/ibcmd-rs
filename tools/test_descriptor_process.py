"""Synthetic child processes only. No descriptor binaries or fixtures needed."""

import os
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import descriptor_process as process


def child(source):
    return [sys.executable, "-B", "-c", source]


class DescriptorProcessTests(unittest.TestCase):
    def test_resources_and_combined_output(self):
        source = """
import os, sys, time
data = bytearray(b'x') * (8 * 1024 * 1024)
print('x' * 262144, flush=True)
print(os.environ['SAMPLE'], file=sys.stderr, flush=True)
while time.process_time() < 0.05:
    pass
print('finished', flush=True)
"""
        text, wall, cpu, peak = process.run(child(source), dict(os.environ, SAMPLE="measured"))
        self.assertEqual(text.splitlines(), ["x" * 262144, "measured", "finished"])
        self.assertGreater(wall, 0)
        self.assertGreaterEqual(cpu, 50)
        self.assertGreaterEqual(peak, 8)

    def test_failure_reports_child_diagnostic(self):
        with self.assertRaisesRegex(RuntimeError, "sample failed"):
            process.run(child("raise SystemExit('sample failed')"), os.environ)

    def test_failed_start(self):
        with self.assertRaisesRegex(RuntimeError, "cannot measure"):
            process.run([sys.executable + ".does-not-exist"], os.environ)

    def test_invalid_resources(self):
        for usage in [(1, 0), (-1, 10), (float("nan"), 10), (1, float("inf"))]:
            with self.subTest(usage=usage), patch.object(process, "_wait", return_value=usage):
                with self.assertRaisesRegex(RuntimeError, "invalid"):
                    process.run(child("pass"), os.environ)

    def test_wait4_units_and_status(self):
        for platform, rss in [("linux", 4096), ("darwin", 4096 * 1024)]:
            proc = SimpleNamespace(pid=123, returncode=None)
            stats = SimpleNamespace(ru_utime=0.125, ru_stime=0.25, ru_maxrss=rss)
            wait4 = patch.object(os, "wait4", return_value=(123, 0, stats), create=True)
            with self.subTest(platform=platform), patch.object(sys, "platform", platform), wait4 as wait:
                self.assertEqual(process._wait(proc), (375.0, 4.0))
                self.assertEqual(proc.returncode, 0)
                wait.assert_called_once_with(123, 0)


@unittest.skipUnless(sys.platform == "win32", "live Win32 process counters")
class PhasePeakTests(unittest.TestCase):
    def test_last_copy_reports_peaks_at_the_end_of_each_phase(self):
        source = """
import sys
data = []
for _ in range(2):
    for phase in ('prepare', 'index', 'output', 'idle'):
        print('descriptor_phase', phase, file=sys.stderr, flush=True)
        assert sys.stdin.buffer.readline() == b'ok\\n'
        if phase != 'idle':
            data.append(bytearray(b'x') * (4 * 1024 * 1024))
print('complete')
"""
        text, peaks = process.phase_peaks(child(source), os.environ, 2)
        self.assertIn("complete", text)
        self.assertEqual(text.count("descriptor_phase"), 8)
        self.assertEqual(len(peaks), 3)
        self.assertLess(peaks[0], peaks[1])
        self.assertLess(peaks[1], peaks[2])
        self.assertGreaterEqual(peaks[2], 24)

    def test_invalid_order_stops_a_waiting_child(self):
        source = "print('descriptor_phase index', flush=True); input()"
        with self.assertRaisesRegex(RuntimeError, "expected.*prepare"):
            process.phase_peaks(child(source), os.environ, 1)

    def test_incomplete_output(self):
        with self.assertRaisesRegex(RuntimeError, "incomplete"):
            process.phase_peaks(child("pass"), os.environ, 1)

    def test_missing_marker_cannot_block_forever(self):
        with patch.object(process, "_PHASE_TIMEOUT", 0.3):
            with self.assertRaisesRegex(RuntimeError, "timed out"):
                process.phase_peaks(child("input()"), os.environ, 1)


if __name__ == "__main__":
    unittest.main()
