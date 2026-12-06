# Integrated verification at af4061f2

Historical run on 2026-12-02, clean source
`af4061f28d0c437f9d9cb4f09bc208554b5ece97`, including master `e45ec2e1`.
`cargo xtask ci` completed successfully: **39 passed**, exit 0. The source
was frozen for the complete run. Baseline and required checks were retained.

The run covered pinned fixtures, corpus governance, physical policy and its
self-test, strict OpenSpec, workspace clippy, Python tooling, schema tests,
workspace tests, root integration suites, selected root library tests,
bounded Form observers, and the empty-temporary-directory check. The main
root integration harness passed 526 tests with 3 explicit opt-ins ignored.

Immutable local start/result receipts identify this exact commit; the result
finished at `2026-12-02T00:34:22.4896698Z`. The full log and per-step logs are
retained with the task's laboratory evidence. No private application tree,
database or path is included in this document.

This is verification of that increment. The subsequent root-required-record
fix, typed structural publication and File RV/date migration increments need
their own integration verification. The open root-record finding prevents
treating this result as final PR approval or completion of #817.

Not run by this command: release build, native micro-corpus parity, SBOM and
the release audit. Complete File/PostgreSQL restructuring, remaining metadata
families, registrations, dynamic/extension transitions and other commands are
still open acceptance work.
