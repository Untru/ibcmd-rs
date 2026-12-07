# Exact ordinary existing populated Catalog PostgreSQL — #817, 2026-12-07

## Scope and provenance

Only one existing ordinary Catalog receives its first own unindexed bounded
String attribute; the affected relation already contains application records.
No generic empty rebuild, widening, index addition, deletion, unrelated
metadata change, extension, extra DBMS/profile or arbitrary interrupted stage
is implied. The shared typed S1 File planner remains authoritative for the
descriptor/DBNames/schema/service postimage. The existing first, body-only,
reset and #884 first-repair admissions remain separate.

Source commits: `5e10833f10c5face2283979ec1907a92978637c7` (typed executor,
resident lifecycle), `8223a649b79fb48b19a9abbd69f6a0d3785eb29a` (real later
module RED), `7c7855ffca22f6e808a242666fac9be7d1084d75` (four review
corrections), `e5478539d93b2be20c0dea57e3775588bf9b641e` (harness reset
arguments only). The final CLI was built from the full corrected production
source and has SHA-256
`141e007c9b6c5a694d6f844033cf558411aa80e9cdcbd99f5da2bd1d442eab06`;
the final separately compiled live test harness has SHA-256
`ca29c8f63e345989fa2b4f919370bb9c25e3172fba30379666bdd2e682e11e62`.
The later unit-only test correction does not change either production
source or this live harness. Rust toolchain 1.95.0, locked offline builds,
local PostgreSQL 18, ordinary task-provided connection. No native
executable, Designer, EDT, license/auth/privilege changes, external runtime,
new dependency or vendor edit.

Historical immutable input manifests (on the F: witness store, read-only):

| Exact build | Historical witness | Manifest SHA-256 |
|---|---|---|
| 8.3.27.2214 | `own-postgres-exact-name-hole-3-5eeabf42` | `4953e70019e4719505487586d6328e5985f232c14f9b5607f673bab41e512a89` |
| 8.5.1.1529 | `own-postgres-exact-name-hole-5-6e9fe17f` | `6be54abab932fbbf7354f8241371fc37840d9cf5f7326dca3ac9a85a3869dc16` |

Both used the exact five-file `initial-canonical-source` and
`B-first-canonical-source` trees and the independently manifest-bound
historical `B-first-rows.json` row witness. The harness verifies the complete
tree/witness content roster before and after; never loads a historical
database. The candidate creates/imports own ordinary source into separately
named disposable databases, seeds two actual affected and two unrelated
records, and validates complete actual source and SQL postimages. The
later-module witness adds a tracked clean-room CommonModule to both input
trees (its body is subsequently modified by a comment); it checks that the
staged descriptor graph is unchanged and an actual body differs.

The earlier dependency audit records historical `63d6497e9`, `bc465fe72`,
`e8fc71ead`, `be8664788`, `9d4f7c41d` and exact name allocation. Runtime
first-attribute admission needed the measured `e57e2ebea` registry class
remap; a genuine initial descriptor-class refusal established that need.
The inline primary index alternates between its measured NG-generation names
because the old name must remain occupied while the new table is created.
The adapter reserves that exact transition, verifies the whole old/new table
and index/type facts, and refuses a third or occupied unclassified name.

## RED and final actual GREEN

Before implementing the executor, the exact own CLI at the preliminary
base (`9bafd96be49722d1fce3521ae000589edca7c645`, executable SHA-256
`9711bd6efd8f587017b801275392f26ff7dd7b58ed0dc67e8c4d3ba9ff3bb99f`)
refused the real populated B-first apply on **both** profiles with
`metadata descriptor changes require a typed service transition`. Complete
held metadata/application receipts remained unchanged. Before correcting
review findings, the exact `5e10833f` CLI (SHA-256
`a7d99d13d3ca929ce33de518f68758212b11a38e0773e9c342ee9e276aa789ce`)
actually committed a later distinct module-only stage while a resident
original existed, and the new regression failed for that precise reason.

Final repeat (corrected executable and harness above), actual PostgreSQL:

| Exact profile | Populated publication lifecycle | Later module / unbound marker |
|---|---|---|
| 8.3.27.2214 | PASS, 35.96 s, field 58 appended after prior max 57 | PASS, 18.60 s |
| 8.5.1.1529 | PASS, 34.66 s, field 55 reuses measured hole below max 57 | PASS, 18.34 s |

Each populated cycle proves:

- A full actual DDL/data/service rehearsal followed by transaction rollback
  preserves the old complete configuration, pending stage, row values,
  application heap/row/index identities and the unrelated relation exactly;
  no new recovery artifact is left.
- Ordinary committed `config apply` actually changes the staged/published
  generations. The complete SQL relation/row/index receipts prove two prior
  affected cells sets with the new String empty and measured row version
  zero; original values and keys survive; new heap/file/index identities
  and xmin renew; unrelated rows and identities stay identical. Schema,
  DBNames and all 16 `.si` payloads are checked against independent historical
  bytes (decompressed where indicated), including the complete SI epoch.
- The actual CLI JSON report binds the resident artifact path, retained
  generation and `process-and-transaction-only` recovery scope. Immediate
  repeat is a metadata/application/recovery-roster no-op. Explicit exact
  recovery restores the original physical generation and original pending
  stage, not merely equal row values; reapply works again.
- Ordinary same-value application UPDATE renews actual xmin. Exact recovery
  consequently refuses; finalization succeeds without modifying the public
  values, identities, xmin or unrelated rows; later recovery cannot recreate
  the removed original. Every resident operation preserves the sealed files.

Each later-module cycle proves a nonempty subsequent module-only main stage
is refused when the retained marker is intact. It then removes only the
owned generated namespace marker on that disposable database: apply again
refuses without changing any complete held metadata, public/retained row
receipt or artifact roster. It restores the exact original marker, uses
own `config reset` to restore the settled main postimage and then exact
resident recovery to restore the old heap and original pending stage. Stage
and reset semantics therefore permit resolution but cannot strand the
resident original through metadata publication. The generated name alone
never grants ownership or permission to delete anything.

The empty logical-publication census is measured in the successful local
cycles; synthetic unit tests independently demand the complete zero count
and all three governing lock names and reject a nonzero, negative, absent
or multiple result. No actual replication publication was created. Artifact
files are flushed before DB commit; Unix additionally checks directory and
ancestor flushes, but Windows has no independently verified directory
flush. This is process/transaction recovery while the retained original and
sealed files exist, not universal host/power-crash durability. Unknown,
missing or changed custody refuses.

## Reproduction and gates

```text
cargo build --locked --offline -p ibcmd-rs --bin ibcmd-rs --no-default-features
cargo test --locked --offline -p ibcmd-config-apply --test postgres_existing_catalog_live --no-run
```

Run the pinned test executable with either
`resident_lease_refuses_later_module_and_unbound_marker` or
`populated_catalog_addition_preserves_cells_and_repeat`, followed by
`--ignored --nocapture --test-threads=1`, separately for each exact profile.
The harness accepts only a supplied local, ordinary disposable-test PG
connection; `IBCMD_RS_PG_TEST_PROFILE=83`/`85`, executable path and SHA-256,
two historical source paths are required. Connection coordinates and secrets
are supplied via the task environment, not logged or committed.

`cargo fmt --all --check`, the physical-adapter policy guard, and OpenSpec
1.6.0 strict validation passed. The 390 preexisting policy records were
preserved exactly; only 13 new empty-path records are included. The new
production code does not introduce guarded numeric slot exceptions.

Final focused gates (locked offline, jobs=2, debug=0, incremental=0):

| Gate | Result |
|---|---|
| `cargo test -p ibcmd-config-apply --lib -- postgres_apply:: snapshot::postgres::` | 18/18 PASS |
| `cargo test -p ibcmd-config-apply --test postgres_existing_protocol --test postgres_snapshot_protocol -- --test-threads=1` | 5/5 + 23/23 PASS |
| `cargo test -p ibcmd-restructure-engine --lib` | 188 PASS, 3 existing snapshot-dependent ignored |
| `cargo clippy -p ibcmd-config-apply -p ibcmd-restructure-engine --all-targets -- -D warnings` | PASS |

The first focused unit attempt found five missing pinned coverage XML
fixtures (not copied yet) and one new test expecting a legacy artifact
without `index_types` to deserialize. The actual strict decoder is correctly
fail-closed. The test now verifies refusal both for an absent field at
decode and an incomplete typed vector at restore admission. The first
synthetic protocol rerun discovered an outdated fake parser expecting only
`public."name"` instead of the new correctly quoted `"public"."name"`;
its test-only correction recognizes both explicit public forms. Both live
executables and the production source are unchanged by these harness/test
corrections. All gates above passed after the corrections. Full integrated
repository CI and independent review are separate merge gates.

## Disposable resource ledger

Each harness owns a unique database and child scratch named by the same
UUID. It checks DB OID/session custody before a normal non-forced drop,
checks the database absent, measures the disposable bytes, verifies the
immediate scratch parent and removes the child only after a roster check.
The runner independently verifies its root empty, removes it and verifies
absence. All final cycle DBs and scratch paths below are removed. Bytes are
measured before deletion; free-before and free-after are C/E/F bytes (host
has concurrent jobs; values are not an estimate of our reclaimed bytes).

| Runner under the owned worktree | Database | DB B | Scratch B | Free before (C/E/F) | Free after (C/E/F) |
|---|---|---:|---:|---|---|
| `run-final-ledger-85-resident` | `ibcmd_817_lease_7037f8b757454d158d5fe69aa172f99a` | 11196095 | 1387079 | 32140472320 / 270590988288 / 254050590720 | 32144400384 / 270590988288 / 254050590720 |
| `run-final-ledger-85-populated` | `ibcmd_817_catalog_ba60cac64aa34fea874192928848aea7` | 11171519 | 2347791 | 32144400384 / 270590988288 / 254050590720 | 32134402048 / 270616150016 / 254046736384 |
| `run-final-ledger-83-resident` | `ibcmd_817_lease_788fec0356b04634b3cde4e06ae60939` | 11179711 | 1383982 | 32134402048 / 270616150016 / 254046736384 | 32116723712 / 270615879680 / 253997875200 |
| `run-final-ledger-83-populated` | `ibcmd_817_catalog_50d1d25c4a334c2cb742f38865849971` | 11146943 | 2347484 | 32116723712 / 270615879680 / 253997875200 | 32081199104 / 270631698432 / 253997875200 |

The first corrected 27 lease attempt passed both refusals but failed due to
the harness passing unsupported `--data` to `config reset`; its database
`ibcmd_817_lease_9e07cd4f43124eb7930a418c7f8b476c` (11204287 B), child
scratch (1383937 B) and runner `run-review-lease-83` were removed/absent;
free 32140132352 / 270558580736 / 254050443264 became
32138567680 / 270575095808 / 254046859264. The next 27 lease and populated
cycles passed, but a 85 attempt refused safely with server 55P03 (catalog
lock unavailable) before structural publication. No policy change or
lock bypass; the final repeat passed. The three runners `run-final-83-resident`,
`run-final-83-populated`, `run-final-85-resident` and their databases
(`ibcmd_817_lease_d08eb60f2b8549f5959efa63104889fd`, 11196095 B / 1383981 B;
`ibcmd_817_catalog_b07f42f8ede84f7196678cacb3c2e628`, 11163327 B / 2347453 B;
`ibcmd_817_lease_32c4e38d1eac4b908adb003c95ed2411`, 10813967 B / 348284 B)
were independently checked absent; PowerShell's table formatter hid the
per-cycle free counters, so the fully logged final repeated cycles above
record all exact free counters. The enclosing free-space bracket was
32145367040 / 270574755840 / 254077648896 to
32140472320 / 270590988288 / 254050590720; no disk reserve was approached.

Earlier dependency and RED/exploratory cycles were also deleted immediately,
including failure paths (UUID suffixes, DB B, child scratch B):

| Scenario | UUID suffix | DB B | Scratch B | Free before (C/E/F) | Free after (C/E/F) |
|---|---|---:|---:|---|---|
| First fixture provision, missing create option | no DB created | 0 | 2 | 34338820096 / 270520655872 / 261178687488 | 34336788480 / 270520393728 / 261148626944 |
| Base RED27 | `d2d6e14b905d4fbfb394cec3a68dd887` | 10950335 | 274225 | 32363692032 / 270519943168 / 260995461120 | 32400592896 / 270519943168 / 260973205696 |
| Base RED85 | `179e61ca54d046dfb2d11af00e3cbd78` | 10909375 | 274292 | 32400592896 / 270519943168 / 260973461504 | 32369065984 / 270519943168 / 260955983872 |
| First attribute class dependency RED27 | `3727f51e428c4e468d763c9b2c38b629` | 10748431 | 274230 | 32552443904 / 270516301824 / 252558811136 | 32552271872 / 270532554752 / 252545572864 |
| NG PK transition dependency RED27 | `c0bb1cf11c30412aab600baf37eb84b7` | 10909375 | 274225 | 32542982144 / 270532497408 / 252454813696 | 32539955200 / 270532497408 / 252455084032 |
| Rehearsal rollback checkpoint (older CLI) | `e47894044d6241da9f4b87f138b2fc20` | 11024063 | 274232 | 32510595072 / 270531567616 / 252011143168 | 32522018816 / 270547968000 / 251939364864 |
| Exploratory 27 GREEN | `8ccf3f914b8a47a3b7ce1ae46b877e58` | 11105983 | 2346739 | 32496373760 / 270547906560 / 252075732992 | 32521801728 / 270547345408 / 252066205696 |
| Exploratory 85 GREEN | `eb6aee71a6884f24b4d1e35ad4bf2a10` | 11196095 | 2346998 | 32216444928 / 270546731008 / 252081090560 | 32246865920 / 270562451456 / 252081078272 |
| Exact later-main RED | `22e6da315bcc42a7af05c90b13e261f5` | 11220671 | 1667848 | 32129667072 / 270559227904 / 252401569792 | 32145453056 / 270558965760 / 252401561600 |

The exploratory runs precede the final policy/refusal corrections and are
not substituted for the exact final profile controls.

The corrected CLI build and all test/clippy runs used separate owned
zero-byte temporary roots beneath `F:\ibcmd-817-existing-catalog-postgres`;
each root was removed and verified absent immediately. The single build
target was retained only for the next focused execution. Final gate
resource counters (C/E/F B):

| Runner | Free before | Free after |
|---|---|---|
| `run-review-correction-build` | 32146964480 / 270558756864 / 253847793664 | 32110059520 / 270558699520 / 253830496256 |
| `run-review-correction-test-build` | 32135180288 / 270558953472 / 253989101568 | 32135065600 / 270558953472 / 254050267136 |
| `run-review-correction-test-build2` | 32144015360 / 270574755840 / 254005620736 | 32145367040 / 270574755840 / 254077648896 |
| `run-review-focused-1` | 32135704576 / 270588092416 / 254048514048 | 32134762496 / 270587985920 / 254048219136 |
| `run-review-focused-2` | 32134762496 / 270587985920 / 254048219136 | 32134225920 / 270605148160 / 253997486080 |
| `run-review-focused-repeat-1` | 32058429440 / 270631968768 / 253997711360 | 32094609408 / 270631968768 / 253997584384 |
| `run-review-focused-repeat-2` | 32094609408 / 270631968768 / 253997584384 | 32120102912 / 270631968768 / 253915979776 |
| `run-review-focused-final-1` | 32110530560 / 270630526976 / 253915652096 | 32088883200 / 270630526976 / 253915570176 |
| `run-review-focused-final-2` | 32088883200 / 270630526976 / 253915570176 | 32069636096 / 270630526976 / 253789405184 |
| `run-review-focused-final-3` | 32069636096 / 270630526976 / 253789405184 | 32106557440 / 270630526976 / 253789405184 |

Only 20 exact pinned public source fixture XMLs (56912 B) were temporarily
copied (git blob hashes independently verified against
`e059932b527bc6e7e3f33916a30c225039076588` before and after copying; no
submodule clone). Their dedicated `tests/fixtures/1c-fixtures/coverage`
copy is **cleanup technically blocked**: the command permission policy
rejected the explicit recursive removal even after an exact resolved-path,
ownership and no-reparse check. The bounded 56912 B copy is neither an
application database nor sensitive; no attempt to bypass the restriction.
The owning worktree is retained pending authorized disposal, not necessary
for future test execution. All disposable database/export/runner roots and
the 3938-file, 2828844782 B owned target were deleted and verified absent
(`cargo clean --target-dir F:\ibcmd-817-existing-catalog-postgres\target`);
free 32097927168 / 270630526976 / 253789405184 became
32097976320 / 270630526976 / 256330035200. No own cargo/rustc processes
were active; no reparse descendants existed in either target or fixture copy.

## Integrated legacy selected-import protocol regression

The initial combined #918 gate at `ab42dfaa1` passed 46/47 steps.
The two failures in root integration were the existing
`own_portable_import_files_stages_only_existing_module_on_both_profiles`
and `own_selected_scalar_templates_stage_and_apply_on_both_profiles`.
Both used the same detached PostgreSQL test responder, which expected
`public."name"` in the bound definition query. The now shared typed
`RelationName::public(...).quoted()` correctly uses `"public"."name"`.
Only the test responder's expected parameter spelling changed; its exact
binding/order check, production implementation and previous assertions
remain unchanged. Independent review confirmed the exact mismatch.

The two focused tests then passed 2/2 (9.80s) using the integrated binary.
The owned test scratch was empty and removed. The shared owned build target
was retained solely for the immediate exact full-gate recheck.
