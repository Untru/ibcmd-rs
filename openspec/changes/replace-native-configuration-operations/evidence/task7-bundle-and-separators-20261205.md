# Task 7 — sealed own bundle and separator replay, 2026-12-05

Product commit `5f08e9fb087900da42b22aad004b3e7d1522232f`, clean build,
SHA-256 `aa2e84bfc58e3a574a4067960a0751663e1e152691398f6cf7e6142c4abcde76`
(143,801,344 bytes). Build identity was verified with an empty PATH; later
commits only change harnesses and documentation. No native executable
was invoked by these runs.

## Actual backend controls

| Backend | Exact platform | Bundle controls | Separator control |
| --- | --- | --- | --- |
| File | 8.3.27.2214 | Three complete independent children, named/bundle bytes agree, occupied/missing/wrong-profile refusals | Independent and simultaneous declarations |
| File | 8.5.1.1529 | Same: three complete children, named/bundle bytes agree, refusal controls | Independent and simultaneous declarations |
| PostgreSQL | 8.3.27.2214 | Four positive bundles including empty, four expected refusals including late missing CAS; complete three children | Empty inventory |
| PostgreSQL | 8.5.1.1529 | Same four positive and four refusal controls | Empty inventory |
| MSSQL | 8.3.27.2214 | Empty absent/existing destination and occupied refusal | Empty inventory |
| MSSQL | 8.5.1.1529 | Empty absent/existing destination and occupied refusal | Empty inventory |

File: six cases, 36/36 command steps; populated trees contain nine files
per profile, 14,840 and 15,272 bytes respectively. Expected descriptor,
role, contained IDs and CDI hashes were decoded from immutable CAS rows,
not extracted from the candidate's output. Native registry stdout controls
matched; the new bundle is not asserted to equal a native bundle format.
All original and copied DB hashes stayed unchanged. Reproducible local
manifest SHA-256:
`38483b019da0a1a9fd0048dace4f88f95f1dbe7f5bc2001a0f7acd9a3a13ed35`.

PostgreSQL: [harness](own-postgres-extension-bundle-harness-20261205.md).
Same exact sealed binary, two disposable databases. Complete typed snapshots
were unchanged on reads, four positive and four refusal controls per
profile; the late missing Role CAS row was restored exactly. Manifests:

- 27: `ffc396aa6c5caf5f00ff0e483dec453dd14f80ea5eddaa30c87bf3fdb097116d`.
- 85: `9fef2ccf4fba146e73a626527200bd7b592ef96ef3efc7bcfcd64d96a28e01d8`.

MSSQL: [harness](own-mssql-extension-bundle-harness-20261205.md).
Both empty-only executions succeeded with complete SQL row/catalog census
unchanged after each read. Manifests:

- 27: `1a2061787d07cb06fb70cead75f8e0adf8cf144104953de74d3fd4273cad9ca7`.
- 85: `216f7823b782cf8299901f554df31080513c4badf9b79bc457cb5672ff182495`.

The populated MSSQL case was attempted twice on unique disposable 27
databases. Both passed the empty separator control and stopped at the
external test setup helper, not at a populated bundle export. A harmless
invalid-argument invocation of the exact PowerShell file independently
returned `AuthorizationManager check failed`, `UnauthorizedAccess`.
No policy change or alternate synthetic seeding was attempted. The 85
populated run was not attempted. Both failed attempts cleaned their databases
and scratch, manifests `c347a0210c448ec74a0ccc043089cb92e3b85a7ba5a58df4719f1fcfe36474e7`
and `3c1976c15b40222338387f9d81847c18fe18ca34e4a7faad8b086c93574ead9c`.
The separately reviewed empty-only runner has no graph input or seed path.

## Verification and acceptance

- Failing-first CLI bundle/parser test, old sealed separator refusal.
- Exact sealed root test selection: 25/25 library, 27/27 integration
  (including the additional frozen hierarchy coverage test); earlier narrow
  crate tests 15/15 and registry proof 1/1. Format check and clippy with
  `-D warnings` on seven affected crates/all targets succeed.
- Physical-adapter policy baseline only adds two empty-file entries; no old
  occurrence changed. Strict OpenSpec validation passed. Independent
  source review and harness review approved. Python harnesses: 8 PostgreSQL
  and 6 MSSQL projection/empty-mode offline controls passed. Full local CI
  remains required before this draft can leave draft status.

The complete directory export and declarative inventory are implemented for
all three local adapters. Do **not** close 7-extension-bundle-export yet:
populated MSSQL semantic replay is open. Do **not** close
7-data-separation-list yet: populated SQL runtime controls and exact
native stdout serialization are open. The exact native bundle format and
atomic batch import, extension lifecycle and other command families are
separate remaining acceptance work. Neither a successful empty database
nor a clean refusal proves universal support.

## Cleanup

File: six disposable case directories and outputs removed, 28,079,764
bytes; both immutable source controls preserved. PostgreSQL: both owned
10,729,151-byte databases dropped, 22 cleanup cycles per profile and all
scratch/output absent. Temporary graph transfers (19,067 and 19,310 bytes)
were removed once the consumer terminated; producer manifests unchanged,
cleanup receipts SHA-256
`993b8bb741b02599574def3e031d98e0a64e57376c79521404e22051d94a77c8`
and `5170f706139351264c9ddeaf5792927ea2587cc813ad3b1ef11566c269e9cdce`.
MSSQL: all four temporary 67,108,864-byte databases (two refused setups,
two successful empty runs) dropped and directories/outputs absent.
Three owned temporary source worktrees retired after integration.
Own build target (3,253,381,415 bytes / 3,891 files) and empty TMP directory
removed after process/link/path checks, absence verified. Only the sealed
143,801,344-byte candidate and compact evidence/runner/logs are retained
for reproducible continuation. F free immediately after cache cleanup:
261,085,777,920 bytes; C 39,454,687,232 bytes.
