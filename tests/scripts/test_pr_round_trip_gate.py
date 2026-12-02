"""Fast-gate control: a diagnostic report must never turn a regression green."""
import importlib.util
import io
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/coverage/publish_round_trip.py"
spec = importlib.util.spec_from_file_location("publish_round_trip", SCRIPT)
publisher = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publisher)


class ReportTests(unittest.TestCase):
    def render(self, value):
        with TemporaryDirectory() as scratch:
            path = Path(scratch) / "report.json"
            if value is not None:
                path.write_text(json.dumps(value), encoding="utf-8")
            output = io.StringIO()
            status = publisher.publish(path, output)
            return status, output.getvalue()

    def test_publishes_multiple_failures_and_preserves_the_nonzero_verdict(self):
        status, report = self.render(dict(
            regressions=["new <first> gap", "changed second gap"],
            resolved=["resolved third gap"], known=["expected fourth gap"],
            summary=["both routes measured"],
        ))
        self.assertEqual(status, 1)
        for evidence in ("new &lt;first&gt; gap", "changed second gap",
                         "resolved third gap", "expected fourth gap"):
            self.assertIn(evidence, report)

    def test_identical_known_gap_and_resolved_gap_are_diagnostic_only(self):
        status, report = self.render(dict(
            regressions=[], resolved=["fixed"], known=["existing"], summary=["1 set"],
        ))
        self.assertEqual(status, 0)
        self.assertIn("existing", report)

    def test_missing_incomplete_or_empty_scope_does_not_pass(self):
        for invalid in (None, {"regressions": []},
                        dict(regressions=[], resolved=[], known=[], summary=[])):
            with self.subTest(value=invalid):
                status, report = self.render(invalid)
                self.assertEqual(status, 1)
                self.assertIn("No complete round-trip report", report)


class EventRoutingTests(unittest.TestCase):
    def test_required_pr_names_remain_and_full_jobs_run_only_after_pr(self):
        workflow = (ROOT / ".github/workflows/offline-e2e.yml").read_text(encoding="utf-8")
        blocks = re.split(r"(?m)^  ([\w-]+):\n", workflow.split("\njobs:\n", 1)[1])
        jobs = dict(zip(blocks[1::2], blocks[2::2]))
        focused = jobs["offline-matrix"]
        full = jobs["offline-full"]
        self.assertIn("if: github.event_name == 'pull_request' || (github.event_name == 'push' && github.ref == 'refs/heads/master')", focused)
        self.assertIn("name: ${{ github.event_name == 'pull_request' && format('Offline matrix ({0})', matrix.name) || 'Focused cache seed (Windows)' }}", focused)
        modes = re.search(r"name: \$\{\{ github\.event_name == 'pull_request' && contains\(github\.event\.pull_request\.labels\.\*\.name, 'ci:cold-cache'\) && fromJSON\('([^']+)'\) \|\| fromJSON\('([^']+)'\) \}\}", focused)
        self.assertIsNotNone(modes, "only explicitly labelled PRs may add a cold-cache run")
        self.assertEqual(json.loads(modes[2]), ["Windows"])
        self.assertEqual(json.loads(modes[1]), ["Windows", "Windows cold-cache"])
        self.assertEqual(
            re.findall(r"(?m)^          - name: (.+)$", full),
            ["Linux", "Windows", "Linux ARM64", "macOS ARM64"],
        )
        self.assertNotIn("needs:", focused)
        self.assertIn("--test coverage_round_trip", focused)
        self.assertIn("submodule update --init --checkout --depth 1", focused)
        self.assertIn("cargo fetch --locked --target", focused)
        self.assertIn("Wait-Job -Job @($fixtures, $trace)", focused)
        self.assertIn("if: always()", focused)
        self.assertNotIn("continue-on-error:", focused)
        self.assertNotIn("--workspace", focused)
        self.assertNotIn("--release", focused)
        self.assertIn("if: github.event_name != 'pull_request'", full)
        self.assertIn("cargo test --locked --workspace", full)
        self.assertIn("cargo build --locked --release", full)

    def test_cold_cache_is_isolated_and_never_restores_or_saves(self):
        workflow = (ROOT / ".github/workflows/offline-e2e.yml").read_text(encoding="utf-8")
        focused = workflow.split("  offline-matrix:\n", 1)[1].split("  offline-full:\n", 1)[0]
        self.assertRegex(focused, r"- name: Restore trusted Cargo cache\s+if: matrix\.name == 'Windows'")
        self.assertRegex(focused, r"- name: Isolate cold Cargo paths\s+if: matrix\.name == 'Windows cold-cache'")
        self.assertIn("CARGO_HOME=", focused)
        self.assertIn("CARGO_TARGET_DIR=", focused)
        self.assertIn("save-if: ${{ github.event_name == 'push' && github.ref == 'refs/heads/master' }}", focused)
        self.assertIn("shared-key: pr-round-trip-lld-v1-${{ matrix.os }}-${{ matrix.target }}", focused)

    def test_warm_replay_cannot_reuse_candidate_binaries(self):
        workflow = (ROOT / ".github/workflows/offline-e2e.yml").read_text(encoding="utf-8")
        focused = workflow.split("  offline-matrix:\n", 1)[1].split("  offline-full:\n", 1)[0]
        self.assertRegex(focused, r"- name: Replay with warm compiler cache\s+if: matrix\.name == 'Windows cold-cache'")
        self.assertIn("$_.source -eq $null", focused)
        self.assertIn("clean --locked @cleanArgs", focused)
        self.assertIn("Candidate executable survived the clean", focused)
        self.assertIn("replay-report.json", focused)
        self.assertIn("Warm replay differs from the cold result", focused)

    def test_compiler_cache_is_pinned_and_only_master_persists_it(self):
        workflow = (ROOT / ".github/workflows/offline-e2e.yml").read_text(encoding="utf-8")
        focused = workflow.split("  offline-matrix:\n", 1)[1].split("  offline-full:\n", 1)[0]
        self.assertIn("sccache-v0.20.1-x86_64-pc-windows-msvc.zip", focused)
        self.assertIn("ca500a01139e9af8d5f5a5e69b6a0dd941ed79ed3399a91cc35bba484fe732fa", focused)
        self.assertRegex(focused, r"- name: Restore trusted compiler cache\s+if: matrix\.name == 'Windows'")
        self.assertIn("SCCACHE_LOCAL_RW_MODE=", focused)
        self.assertIn("READ_ONLY", focused)
        self.assertIn("ibcmd-pr-cold-sccache-v1", focused)
        self.assertIn("RUSTC_WRAPPER=", focused)
        self.assertIn("sccache --show-stats --stats-format=json", focused)
        self.assertRegex(focused, r"- name: Save trusted compiler cache\s+if: github\.event_name == 'push' && github\.ref == 'refs/heads/master' && matrix\.name == 'Windows'")
        self.assertIn("fromJSON(steps.compiler-stats.outputs.writes || '0') > 0", focused)
        self.assertNotIn("pull_request_target", workflow)

    def test_trace_suite_overlaps_build_but_remains_blocking(self):
        workflow = (ROOT / ".github/workflows/offline-e2e.yml").read_text(encoding="utf-8")
        focused = workflow.split("  offline-matrix:\n", 1)[1].split("  offline-full:\n", 1)[0]
        self.assertIn("$trace = Start-Job", focused)
        self.assertIn("python -m unittest discover -s scripts/apply-trace/tests -p 'test_*.py'", focused)
        self.assertIn("Wait-Job -Job @($fixtures, $trace)", focused)
        self.assertIn("if ($trace.State -ne 'Completed')", focused)
        self.assertIn("sql-trace.log", focused)


if __name__ == "__main__":
    unittest.main()
