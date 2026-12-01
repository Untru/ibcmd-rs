# Focused round trip — #822

Local Windows measurement, base `c948ca97`, pinned public corpus `c867cbe9`.

- Negative test before the reporting change: `cargo test --locked -p ibcmd-rs --test coverage_round_trip --no-default-features round_trip_expectations_fail_on_regressions_and_report_fixes -- --exact` exited 101 because a reproduced known gap was absent from the report. Cold target compilation took 315 s; this is compilation only, not total CI time.
- After the change: `cargo xtask pr-ci` passed all five focused tests, with `IBCMD_ROUND_TRIP_REPORT` set. Elapsed 92.4 s after the first compile, including a 6.63 s recompilation of the changed test target. No platform or SQL was used.
- CF: 27 sets, 7 with whole-set refusals, 3113 variants compared, 3080 equal, 33 listed gaps. File infobase: 4 sets, 1 with a whole-set refusal, 2605 variants compared, 2604 equal, 1 listed gap. The report lists 139 exact known entries (including file-level refusals), three entries no longer refused, and zero new or changed entries. The pinned native corpus and baseline were not changed.
- `python tests/scripts/test_pr_round_trip_gate.py`: 4 passed (including more than one regression in one report and incomplete-report rejection). `python tests/scripts/test_ci_scope.py`: 15 passed. Strict OpenSpec: passed.
- [First hosted pass on 53b6c992](https://github.com/Untru/ibcmd-rs/actions/runs/46733998841): Linux 3m43s (132 s compilation, 44 s measurement), Windows 4m53s (116 s compilation, 50 s measurement). Full matrix skipped on the PR; both hosted report artifacts contained 139 known entries, three resolutions, and no regression.
- [Hosted overlap experiment on 96b0eb33](https://github.com/Untru/ibcmd-rs/actions/runs/46735547104): both focused tests passed. Linux 2m27s (97 s build/fixture stage, 29 s measurement), Windows 3m57s (126 s build/fixture stage, 49 s measurement). These are runner durations with the repository dependency cache available; the 2–3 minute budget was met on Linux in this run, not Windows. The experiment's separate formatting check rejected the reordered import; corrected in the following commit and rechecked locally.
- [Windows-only candidate e33aff3e](https://github.com/Untru/ibcmd-rs/actions/runs/46737181475): Windows passed in 4m53s, OpenSpec and Quality passed, and no Linux round-trip status was emitted. The Windows artifact contains 139 known entries, three no longer refused, and no regression.
- Full local verification caught `every_suite_file_is_built` treating the comparison helper as an integration suite. It failed with `declared suites without a file: ["coverage_compare"]`. Nesting the helper under `coverage_corpus` kept the inventory control intact; `cargo test --locked -p ibcmd-rs --test integration --no-default-features every_suite_file_is_built -- --exact` then passed.

## Verification inputs

For the local rerun after the suite-inventory fix: commit
`7609d3d3c1f0b1075b45b0907f5cac84b435ed85`, Windows build 10.0.28000,
Rust 1.95.0, debug `ibcmd-rs 0.7.0` SHA-256
`3b9b157ae93088f807e99dbc0e161dd821feecd4c051f32d7675c9545d632eaf`.
This hash identifies the binary used by the full local rerun, not by the
earlier timing runs. The pinned public oracle is commit
`c867cbe9eff03a001968f615324a11e0986375c0`, `coverage` Git tree
`e57f055374c411e7416fb29dc01363495e78d10d` (includes CFE, EPF and ERF),
and the reviewed gap baseline Git blob
`e97c5fe63d9a3a7651fe4c3cedd30f1ba9d0302b`. The combined native
configuration trees, keyed by the reference platform version, are:

| Reference platform | Git tree at `coverage/<platform>/combined/native` |
| --- | --- |
| 8.3.27.2214 | `9796f8973744903df393d316d03cc8ff7bc35b62` |
| 8.3.27.2342 | `ef7fbac99d90f000ee635ab5ebe00c692e6f8998` |
| 8.5.1.1150 | `7cd9b1b7cf23e92b6b95228851a4ec26235f961f` |
| 8.5.1.1529 | `cb682f43f8174b1377ba5ab0d7d9dc83cc2b45c1` |

The locally generated trees were disposable; byte comparisons and
per-file oracle hashes are checked by the test. No 1C installation
was used for the verification.

## Full verification and rollout

- `cargo xtask ci --keep-going` on `7609d3d3`: **38/38 steps passed**.
  Workspace crates: 4969 passed and 92 ignored; root integration targets:
  614 passed and 5 ignored; root library: 955 passed and 7 ignored; no
  failures. The unchanged inventory test passed in the full integration
  target as well as in the focused reproduction. The local command does
  not run the hosted release build, SBOM, release audit or native
  micro-corpus verification.
- [Hosted Windows-only gate on the fix](https://github.com/Untru/ibcmd-rs/actions/runs/46742434505):
  Windows 3m51s, OpenSpec and Quality passed. The repeated
  [VS Code Ubuntu job](https://github.com/Untru/ibcmd-rs/actions/runs/46742434523)
  passed on the same SHA after one earlier extension-host version resolution
  failure; the VS Code workflow was not edited.
- Retired only `Offline matrix (Linux)` from the required statuses of
  master with owner authorization. Before/after readback preserved the three
  remaining checks and their GitHub App bindings, strict status checks,
  administrator enforcement and all other protection settings. Linux
  remains in the full matrix and release verification. The 2–3 minute
  Windows budget remains an optimization target, not a claimed result.

Independent review found that removing all combined EPF cases could leave
no missing entry in the gap baseline. The new
`round_trip_requires_a_proven_case_in_each_requested_family` test failed
before the inventory check (missing list empty instead of file infobase
and EPF) and passed after it. The check now requires an actual measured
combined case with platform-proven native files for each requested family;
entirely platform-refused fixtures do not satisfy the requirement. A second
negative control proved that whole-set and individual conversion refusals
must not count as coverage: the test returned only missing EPF instead of
file infobase, CFE and EPF before matching the actual per-variant comparison
verdict. Either equal or different XML counts as a completed comparison.
Absent coverage appears in the regression report without suppressing the
other measured outcomes.
