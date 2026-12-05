# Immediate cleanup of owned laboratory scratch

The common own-only SQL runner now removes verified disposable scratch
after each case, including a failed import/apply or source-only control.
The same cleanup is inherited by managed-form, FunctionalOption, distributed
registration, retained Role and scheduled-job drivers. It first stores the
per-case manifest, source hash inventories, normalized database snapshots,
command results and needed small evidence. It verifies exact database
absence and the unique owned case/SQL directory identity, checks process
references and every descendant for links, then removes only known
disposable paths. Each removal and byte count is read back and recorded;
unknown directories or unresolved recovery state are retained explicitly
and make cleanup incomplete. SQL Server raw duplicate snapshot files and
disposable backups are removed once their evidence is recorded; an
unconverted raw snapshot is retained as an individually identified
diagnostic. The FunctionalOption generated seed is shared only for its
immediate backend pair and pruned after that profile finishes.

The exact retained Rights/header file pair is deliberately preserved for
independent re-verification; full generated source trees become their hash
inventories. `verify-own-role-rights-receipt.py` accepts the compact receipt
with exactly those independently bound files and still re-verifies legacy
immutable full-tree receipts without alteration. No native source process
is invoked. The project agent instructions require immediate per-cycle
cleanup with the same ownership and evidence boundaries.

## Real cleanup controls, sealed `0f7bb6a1b96cc2c871154946e4240e8e36976354`

| Case | Result | Scratch bytes removed | Immutable run receipt SHA-256 |
| --- | --- | ---: | --- |
| PG27 EventSubscription, blocked catalog lock | Safe refusal; exact preimage and database absence verified | 4,064,028 | `2def3d8d70b2ba246dec02fd497ca00baeaab33860554fac4726ed01c8a1fb21` |
| PG27 EventSubscription, retry after no held client locks | Full forward/reverse/repeat passed; all case directories removed | 8,791,386 | `d759f3d92015ea3bfee919f67e144e1973d4d4304fce6cbe6f7f03e9e346ee91` |
| MSSQL27 EventSubscription | Full forward/reverse/repeat passed; all case directories and exact owned physical SQL directory absent | 8,210,620 | `fb98d5e544facf1009929c7b52340ce5a87fa75ca9f95c15ca0cd7752906e3ec` |
| PG27 Role Rights | Full lifecycle and independent read-only verification of compact receipt passed; only four exact Rights/header files retained | 8,557,942 | `76dc192f7a7b85e64d41e6166cc83eb253163d111f0c3e7eaed55bf277016033` |
| PG27 FunctionalOption order/privilege | Three directed operations, inverse/repeat passed; case data and shared generated seed absent | 5,457,046 | `7ae0cb50ac50a2bf0c3167032b9ad11eae9f2146c7d210b071f7a190a3e2b1a7` |

All five receipts record `scratch.complete=true`, verified database
absence, and preserved normalized snapshots/logs. The failed cycle remains
a failed product cycle rather than being reclassified as success. Existing
historical native and own receipts are not modified.

Offline tests additionally exercise source/receipt preservation, refusal of
an out-of-scope path, link refusal where the OS supports creation, compact
Rights evidence, and cleanup of a duplicate raw SQL census and backup while
retaining an unconverted snapshot. Python test execution is included in the
existing Platform evidence harness and local xtask CI mirror; no mandatory
check is removed. The expanded own offline suite passed 10 tests with one
Windows symlink-creation skip; the inherited census suite passed 7/7, and
all 11 xtask unit tests passed. The compact and historical full-tree Rights
receipts were both independently reverified without modification.

Two redundant, confirmed-idle local development Cargo targets were cleaned
using `cargo clean --target-dir` after the verification cycle (635.0 MiB
and 51.0 GiB reported by Cargo; both target paths verified absent). The
single warm target for the imminent integrated build was retained, together
with sealed binaries and immutable receipts. Historical release caches and
other agents' targets were not removed by these commands.
