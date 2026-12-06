# Integrated checkpoint: retained-source retirement (2026-12-05)

This is an intermediate #817 verification of the shared source-stage
retirement changes, new owner field routes and integration of master
`ee3ebbf70`, not completion of the full replacement objective. The sealed
own-only executable identifies clean commit
`b958f5af57670f8aa6c01e89a2a8640b858504c5`, SHA-256
`f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`,
with the pinned fixture revision `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
The binary was verified with an empty PATH and not replaced while the
disposable backend cases ran.

## Local affected checks

`cargo xtask check --keep-going --base dd1739ca84732731c547c033341d44f405455792`
completed all 13 affected test suites and the root compile/format steps.
The original combined invocation had one failed Clippy component; the two
test-only assertion lints were corrected in `78edc43f7` and the exact
Clippy component rerun successfully. No production semantics changed.

| Suite | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| apply-check | 133 | 0 | 6 |
| config-apply | 505 | 0 | 47 |
| dump | 1374 | 0 | 1 |
| form-body | 609 | 0 | 0 |
| form-native | 50 | 0 | 0 |
| form-schema | 35 | 0 | 0 |
| form-writer | 80 | 0 | 1 |
| metadata-model | 119 | 0 | 0 |
| module-blob | 32 | 0 | 0 |
| restructure-engine | 454 | 0 | 1 |
| restructure | 68 | 0 | 0 |
| schema | 141 | 0 | 0 |
| root integration `dropin_cli::` | 17 | 0 | 0 |
| **Total** | **3617** | **0** | **56** |

The ignored set retains the existing annotations; these are not claimed
executed. The physical-adapter policy and strict OpenSpec validators also
passed, with no new allowance. The original exact logs and follow-up
component results are preserved in the lab `verify-20261205-01` receipt.
No full final `cargo xtask ci` success is claimed for this checkpoint.

## Own-only live evidence on the same seal

- [File owner field addition/retirement](retained-reference-owner-fields-20261205.md):
  both exact profiles, 28/28 public operations including recovery/repeat.
- [FunctionalOption order/privilege and programmatic location](functional-option-native-domain-order-20261204.md):
  8/8 real SQL cases across PostgreSQL/MSSQL and both profiles, including
  four populated programmatic cases.
- [ScheduledJob body regression](retained-scheduled-job-publication-20261204.md#integrated-regression-replay-2026-12-05):
  4/4 real SQL cases, 20/20 lifecycle stages and four unchanged negative
  controls.

All completed disposable databases were dropped, exact absence checked,
and scratch data removed per case. The retained physical-owner SQL and
InformationRegister matrices, other source/structural families, complete
Coverage and required CI still need their own acceptance evidence.
