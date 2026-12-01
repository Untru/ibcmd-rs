# Focused round trip — #822

Local Windows measurement, base `c948ca97`, pinned public corpus `c867cbe9`.

- Negative test before the reporting change: `cargo test --locked -p ibcmd-rs --test coverage_round_trip --no-default-features round_trip_expectations_fail_on_regressions_and_report_fixes -- --exact` exited 101 because a reproduced known gap was absent from the report. Cold target compilation took 315 s; this is compilation only, not total CI time.
- After the change: `cargo xtask pr-ci` passed all five focused tests, with `IBCMD_ROUND_TRIP_REPORT` set. Elapsed 92.4 s after the first compile, including a 6.63 s recompilation of the changed test target. No platform or SQL was used.
- CF: 27 sets, 7 with whole-set refusals, 3113 variants compared, 3080 equal, 33 listed gaps. File infobase: 4 sets, 1 with a whole-set refusal, 2605 variants compared, 2604 equal, 1 listed gap. The report lists 139 exact known entries (including file-level refusals), three entries no longer refused, and zero new or changed entries. The pinned native corpus and baseline were not changed.
- `python tests/scripts/test_pr_round_trip_gate.py`: 4 passed (including more than one regression in one report and incomplete-report rejection). `python tests/scripts/test_ci_scope.py`: 15 passed. Strict OpenSpec: passed.
- [First hosted pass on 53b6c992](https://github.com/Untru/ibcmd-rs/actions/runs/46733998841): Linux 3m43s (132 s compilation, 44 s measurement), Windows 4m53s (116 s compilation, approximately 57 s measurement); full matrix skipped on the PR and all four required names passed. This first measurement does not establish the 2–3 minute target.
