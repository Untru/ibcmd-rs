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


def database_report(candidate):
    head, pin = candidate["revision"], candidate["fixtures"]
    return dict(revision=head, fixtures=pin, passed=True, end_verified=True, binary_sha256="a" * 64,
                source=dict(revision=head, gitlink_head=pin, gitlink_index=pin, corpus_head=pin, clean=True))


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

    def test_incremental_catalog_owner_tree_evidence_is_required_at_each_width(self):
        name = "mssql_dump::model_export::tests::incremental_catalog_reuses_the_tree_read_for_ownership"
        for width in ("1", "4"):
            with self.subTest(width=width):
                after = copy.deepcopy(self.after)
                rows = after["incremental"][width]
                rows[:] = [path for path in rows if path != name]
                with self.assertRaisesRegex(ValueError, "incremental"):
                    d1.compare(self.before, after)

    def test_incremental_evidence_includes_tuple_reuse_and_invalid_child_count(self):
        for name in ("incremental_tuple_descriptors_render_without_decoding_again",
                     "incremental_publication_preserves_the_subsystem_child_count_error"):
            with self.subTest(name=name):
                after = copy.deepcopy(self.after)
                rows = after["incremental"]["4"]
                rows[:] = [path for path in rows if not path.endswith("::" + name)]
                with self.assertRaisesRegex(ValueError, "incremental"):
                    d1.compare(self.before, after)

    def test_final_state_and_independent_counters(self):
        for bad in (dict(stored=2), dict(normalized=1), dict(upgraded=1), dict(files=0),
                    dict(decodes=0), dict(fields=1), dict(state="Tree"), dict(state="Pending"),
                    dict(state="Deferred"), dict(state="Indexed")):
            after = copy.deepcopy(self.after)
            for case in after["cases"][:2]:
                case["observation"]["groups"][0].update(bad)
            with self.assertRaises(ValueError, msg=str(bad)):
                d1.compare(self.before, after)

    def test_shared_candidate_keeps_test_and_cli_digests_separate(self):
        self.after["binary_sha256"] = "b" * 64
        db = database_report(self.after)
        evidence = d1.link_database(self.after, db)
        self.assertEqual(evidence, dict(test_sha256="b" * 64, cli_sha256="a" * 64))
        for change in (dict(passed=False), dict(passed="false"), dict(end_verified=False), dict(binary_sha256=""),
                       dict(revision="d" * 40), dict(fixtures="a" * 40)):
            with self.assertRaises(ValueError, msg=change):
                d1.link_database(self.after, {**db, **change})
        for key in ("revision", "gitlink_head", "gitlink_index", "corpus_head", "clean"):
            with self.assertRaises(ValueError, msg=key):
                d1.link_database(self.after, {**db, "source": {**db["source"], key: None}})
        del self.after["binary_sha256"]
        with self.assertRaises(ValueError):
            d1.link_database(self.after, db)


class RunnerTests(TestCase):
    def test_pinned_comparison_checks_both_reports_against_the_frozen_tree(self):
        runner = load_runner()
        head, pin = "c" * 40, "e" * 40
        before, after = report(d1.BASELINE), report(head)
        after["binary_sha256"] = "b" * 64
        database = json.dumps(database_report(after)).encode()
        args = ["measure-descriptors.py", "--compare", "old", "new", "--revision", head, "--database-report", "db"]
        with mock.patch.object(runner.sys, "argv", args), \
                mock.patch.object(Path, "read_text", side_effect=[json.dumps(before), json.dumps(after)] * 3), \
                mock.patch.object(Path, "read_bytes", return_value=database), \
                mock.patch.object(runner, "checkout", side_effect=[(head, pin), (head, "f" * 40), ("d" * 40, pin)]) as tree, \
                mock.patch("builtins.print") as emit, mock.patch.object(runner.sys, "stderr"):
            runner.main()
            tree.assert_called_once_with(head)
            result = json.loads(emit.call_args.args[0])
            self.assertEqual(result["database_report_sha256"], runner.digest(database))
            self.assertEqual(result["binaries"]["cli_sha256"], "a" * 64)
            for _ in range(2):
                with self.assertRaises(SystemExit) as failure:
                    runner.main()
                self.assertEqual(failure.exception.code, 1)
            emit.assert_called_once()

    def test_incremental_override_changes_build_identity_but_target_dir_does_not(self):
        flags = load_runner().build_flags
        default = flags({"CARGO_TARGET_DIR": "d1"})
        self.assertEqual(default, flags({"CARGO_TARGET_DIR": "candidate"}))
        self.assertNotEqual(default, flags({"CARGO_INCREMENTAL": "0"}))

    def test_wrong_revision_stops_before_build(self):
        runner = load_runner()
        with mock.patch.object(runner, "output", return_value="a" * 40), \
                mock.patch.object(runner, "build") as build, \
                self.assertRaisesRegex(ValueError, "revision"):
            runner.measure(True, "b" * 40)
        build.assert_not_called()

    def test_candidate_runner_must_belong_to_checkout_except_on_d1(self):
        runner = load_runner()
        head, pin = "a" * 40, "e" * 40
        def git(*args):
            if "ls-tree" in args:
                return f"160000 commit {pin}\t{runner.FIXTURES}"
            if "--stage" in args:
                return f"160000 {staged} 0\t{runner.FIXTURES}"
            return head

        root = Path(runner.__file__).resolve().parents[1]
        staged = pin
        with mock.patch.object(runner, "output", side_effect=git), \
                mock.patch.object(Path, "cwd", return_value=root.parent) as cwd:
            with self.assertRaisesRegex(ValueError, "runner"):
                runner.checkout(head)
            head = d1.BASELINE
            self.assertEqual(runner.checkout(head), (head, pin))
            head = "a" * 40
            cwd.return_value = root
            self.assertEqual(runner.checkout(head), (head, pin))
            staged = "f" * 40
            with self.assertRaisesRegex(ValueError, "staged"):
                runner.checkout(head)

    def test_candidate_may_not_change_its_timer_without_changing_revision(self):
        runner = load_runner()
        def git(*args):
            if "ls-tree" in args:
                return f"160000 commit {'c' * 40}\t{runner.FIXTURES}"
            if "--stage" in args:
                return f"160000 {'c' * 40} 0\t{runner.FIXTURES}"
            if "diff" in args:
                return runner.HARNESS
            if "status" in args or "ls-files" in args:
                return ""
            return "c" * 40

        with mock.patch.object(runner, "output", side_effect=git), \
                mock.patch.object(Path, "cwd", return_value=Path(runner.__file__).resolve().parents[1]), \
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
            partial = [line for line in lines if "incremental_subsystems_" not in line]
            self.assertEqual(len(partial), len(lines) - 1)
            run.return_value = ("".join(partial) + f"test result: ok. {len(partial)} passed; 0 failed",)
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
