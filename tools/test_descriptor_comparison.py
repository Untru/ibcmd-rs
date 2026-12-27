import copy
import importlib.util
import json
from pathlib import Path
from unittest import TestCase, mock

import descriptor_comparison as d1


def load_runner():
    spec = importlib.util.spec_from_file_location("runner", Path(__file__).with_name("measure-descriptors.py"))
    runner = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(runner)
    return runner


def report(revision):
    data = dict(revision=revision, harness_sha256=d1.D1_HARNESS if revision == d1.BASELINE else "c" * 64,
                model_sha256=d1.D1_MODEL if revision == d1.BASELINE else "d" * 64,
                fixtures="e" * 40, cases=[], environment=dict(
        profile="iter", os="win32", machine="machine", rustc="rustc version", build_flags="flags"))
    if revision != d1.BASELINE:
        data["incremental"] = {str(w): list(d1.INCREMENTAL) for w in d1.WORKERS}
    for platform, copies in d1.CASES:
        for workers in d1.WORKERS:
            samples = [dict.fromkeys(d1.TIMES + d1.PHASE_CPU + d1.PHASE_PEAK, v) for v in (12, 11, 90)]
            case = dict(platform=platform, workers=workers, copies=copies, samples=samples)
            if copies == 1:
                baseline = revision == d1.BASELINE
                group = dict(kind="Catalog", state="Indexed" if baseline else "Xml",
                             registered_ir=True, rows=1, stored=1, normalized=0,
                             upgraded=0, decodes=1, files=1, fields=int(baseline))
                case["observation"] = dict(platform=platform, workers=workers,
                                           descriptors=1, archive=2, texts=1, outside_descriptors=1,
                                           xml_sha256="a"*64, inventory_sha256="b"*64, groups=[group])
            data["cases"].append(case)
    return data


class ComparisonTests(TestCase):
    def setUp(self):
        self.before = report(d1.BASELINE)
        self.after = report("c" * 40)

    def test_all_cases_use_raw_medians_and_expose_regressions(self):
        case = self.after["cases"][-1]
        case["medians"] = dict(wall_ms=1)
        case["samples"][0]["wall_ms"] = 15
        result = d1.compare(self.before, self.after)
        self.assertEqual(len(result["cases"]), 6)
        self.assertEqual(result["cases"][-1]["candidate"]["wall_ms"], 15)
        self.assertEqual(result["cases"][-1]["delta_percent"]["wall_ms"], 25)

    def test_missing_and_duplicated_cases_or_workers_are_not_measurements(self):
        for mutate in (lambda c: c.pop(), lambda c: c.__setitem__(1, c[0]),
                       lambda c: c[-1]["samples"].pop(),
                       lambda c: c[0]["observation"].update(workers=4),
                       lambda c: c[0]["samples"][0].update(cpu_ms=float("nan"))):
            after = copy.deepcopy(self.after)
            mutate(after["cases"])
            with self.assertRaises(ValueError):
                d1.compare(self.before, after)

    def test_reference_harness_is_pinned(self):
        self.before["harness_sha256"] = "f" * 64
        with self.assertRaisesRegex(ValueError, "harness"):
            d1.compare(self.before, self.after)

    def test_incompatible_build_and_pin(self):
        for field in ("fixtures", "revision", "machine", "rustc", "build_flags", "profile"):
            after = copy.deepcopy(self.after)
            (after if field in after else after["environment"])[field] = ""
            with self.assertRaises(ValueError, msg=field):
                d1.compare(self.before, after)

    def test_path_or_bytes_mismatch_across_workers_or_revisions(self):
        for key in ("inventory_sha256", "xml_sha256"):
            for count in (1, 2):
                after = copy.deepcopy(self.after)
                for case in after["cases"][:count]:
                    case["observation"][key] = "d" * 64
                with self.assertRaises(ValueError, msg=key):
                    d1.compare(self.before, after)

    def test_stored_ir_fields_are_not_pending_captures(self):
        # #1486 counts typed StoredField values before projection, including
        # inline children. The raw XML still has to agree with both references.
        for case in self.after["cases"][:2]:
            case["observation"]["groups"][0].update(state="Ir", fields=2)
        self.assertEqual(len(d1.compare(self.before, self.after)["cases"]), 6)

    def test_missing_incremental_evidence_fails(self):
        self.after["incremental"] = {"1": [], "4": []}
        with self.assertRaisesRegex(ValueError, "incremental"):
            d1.compare(self.before, self.after)

    def test_final_state_and_independent_counters(self):
        for bad in (dict(stored=2), dict(normalized=1), dict(upgraded=1), dict(files=0),
                    dict(decodes=0), dict(fields=1), dict(state="Tree"), dict(state="Pending"),
                    dict(state="Deferred"), dict(state="Indexed")):
            after = copy.deepcopy(self.after)
            for case in after["cases"][:2]:
                case["observation"]["groups"][0].update(bad)
            with self.assertRaises(ValueError, msg=str(bad)):
                d1.compare(self.before, after)


class RunnerTests(TestCase):
    def test_candidate_may_not_change_its_timer_without_changing_revision(self):
        runner = load_runner()
        def git(*args):
            if "diff" in args:
                return runner.HARNESS
            if "status" in args or "ls-files" in args:
                return ""
            return "c" * 40

        with mock.patch.object(runner, "output", side_effect=git), \
                mock.patch.object(Path, "read_bytes", return_value=b"edited timer"), \
                self.assertRaisesRegex(ValueError, "uncommitted"):
            runner.provenance()

    def test_worker_mismatch_and_zero_tests_fail(self):
        runner = load_runner()
        line = "descriptor_ms workers=4 prepare=1.1 index=2 output=3.3 projection=1.3\n"
        for output in (line, line + "test result: ok. 0 passed; 0 failed",
                       line * 2 + "test result: ok. 1 passed; 0 failed"):
            with self.assertRaises(ValueError):
                runner.checked_output(output, 4)
        with self.assertRaises(ValueError):
            runner.checked_output(line + "test result: ok. 1 passed; 0 failed", 1)

    def test_filtered_success_cannot_hide_a_missing_incremental_test(self):
        runner = load_runner()
        lines = [f"test {name} ... ok\n" for name in d1.INCREMENTAL]
        with mock.patch.object(runner, "run") as run:
            run.return_value = ("".join(lines[1:]) + "test result: ok. 2 passed; 0 failed",)
            with self.assertRaisesRegex(ValueError, "incomplete incremental"):
                runner.incremental("test.exe", 4)
            run.return_value = ("".join(reversed(lines)),)
            self.assertEqual(runner.incremental("test.exe", 4), list(d1.INCREMENTAL))
            args, env = run.call_args.args
            self.assertEqual(args, ["test.exe", "--exact", "--test-threads=1", *d1.INCREMENTAL])
            self.assertEqual(env["IBCMD_RS_WORKERS"], "4")

    def test_windows_probe_is_separate_from_timing(self):
        runner = load_runner()
        text = "descriptor_ms workers=1 prepare=10 index=20 output=30 projection=12\ntest result: ok. 1 passed; 0 failed\n"
        probe = text.replace("prepare=10", "prepare=99") + "descriptor_cpu_ms prepare=15 index=31 output=45\n"
        with mock.patch.object(runner.sys, "platform", "win32"), \
                mock.patch.object(runner, "run", return_value=(text, 88, 75, 35)) as timed, \
                mock.patch.object(runner, "phase_peaks", return_value=(probe, [10, 15, 30])) as diag:
            result = runner.sample(["process"], {}, 1, 8, True)
        self.assertEqual(result["prepare_ms"], 10)
        self.assertEqual(result["projection_ms"], 12)
        self.assertEqual(result["index_cpu_ms"], 31)
        self.assertEqual(result["output_peak_MiB"], 30)
        timed.assert_called_once_with(["process"], {})
        diag.assert_called_once_with(["process"], {"DESCRIPTOR_PHASES": "1", "DESCRIPTOR_ACK": "1"}, 8)
        self.assertEqual(json.loads(json.dumps(result))["peak_MiB"], 35)
