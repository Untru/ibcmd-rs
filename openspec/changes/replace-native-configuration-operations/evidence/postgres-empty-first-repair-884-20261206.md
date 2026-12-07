# #884: bounded own PostgreSQL first-recovery checkpoint (2026-12-06)

## Exact scope

Base `07802add1165b79441c4cb9178eb992527ed07b7`; RED
`61055c2be23596186a1c0edd285b6666866eda68`; implementation
`e7de72b1913b31e4b95ce515ee8c9d4f23bc7663`; tested code and wire-peer
updates `12375e49763129b20028dc056b213e93980c9a58`.

The supported slice is an explicitly profiled ordinary first preparation,
the coherent retained core name book/schema, exact `.new` physical copies,
the represented prospective mobile service and optional exact complete
prospective name book/SI, and empty exact typed pending tables. It does
not admit the EDS reservation/owner registry or populated/generated-seed
cohorts. SQL Server settled no-op remains as before; SQL Server
interruption, later removal states, native full replay and full #884
acceptance remain open. No native platform process, live SQL client, or
permission/authentication change was run in this checkpoint.

The retained PostgreSQL core-query and 72-hash records are byte-identical
Git blobs to `fc720370f`, independently of the candidate adapter:

- `repair_core.sql`: `01c45821e69188d14680cc9ca46ecdc7a87d792e`
- `postgres-repair-core-sha256.json`: `2a6e9071af5405ab41bf293602328304ad43c715`

## Reproduce and verify

Rust 1.95.0 (repository pin), `--locked`, three jobs, development debug
symbols/incremental off. Fixture pin `e059932b527bc6e7e3f33916a30c225039076588`;
only needed files were copied from the existing read-only pin and checked
with `git rev-parse <pin>:<path>` and `git hash-object --no-filters`.

| Command / control | Outcome |
|---|---|
| `cargo test --locked -p ibcmd-config-apply --lib prepared_empty_sql_generation_matches_exact_first_stage_on_both_profiles -- --nocapture` on RED | Exit 101, correct refusal: `interrupted SQL first-publication repair requires unimplemented catalog and prospective-service recovery proof`. Fixture builds the exact typed pending models before reaching that guard. |
| Same target after implementation | PASS; both 8.3.27 and 8.5.1 explicit profiles, complete Catalog/Document preparation, exact schema declaration and retained stage/services, successful projected first continuation. |
| `cargo test --locked -p ibcmd-config-apply --lib postgres_apply::repair -- --nocapture` | 5/5; early and complete prospective name/SI variants, substituted clone/book, malformed/nil mobile, unknown Params/Files, wrong pending declaration/later status, seeded Enum refusal, exact index-role name normalization and index-key difference. |
| Held PostgreSQL loopback (`held_pending_drop_and_marker_receipts_fail_closed`) | 8 cases per profile: successful exact pending drop/marker and commit; populated count refuses before DROP; raw preimage substitution refuses before DROP; bad DROP completion, UPDATE 0, postimage substitution, retained-table OID drift and COMMIT reporting ROLLBACK all refuse. The peer exercises the actual held command owner and selected physical row-count guard, **not** the real full core/catalog attestation. |
| `cargo test --locked -p ibcmd-config-apply --test postgres_snapshot_protocol` | 23/23 including initial/returned ordinary OID admission, combined expected-stage refusal and settled exact completion. |
| `cargo test --locked -p ibcmd-config-apply` at `12375e4` | 326 passed, 0 failures; 254 unit + 2 reset + 18 File snapshot + 10 first planner + 4 existing/seeded PG wire + 23 PG owner + 15 snapshot; 2 live tests ignored. |
| `cargo fmt --all --check`; `cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings` | PASS at the tested code head. |
| `cargo xtask affected --base 07802add1165b79441c4cb9178eb992527ed07b7` | `cargo test --locked -p ibcmd-config-apply` plus root/gate checks. |
| `cargo xtask check --base 07802add1165b79441c4cb9178eb992527ed07b7` | Format and strict workspace crate clippy PASS. Root compile stopped before the affected test step: E0308 mutability mismatches in `src/dropin/extension_save/sql.rs:427:18,428:19,445:52`. |
| `cargo check --locked -p ibcmd-rs --all-targets --no-default-features --message-format=short` on **detached exact base** `07802add1165b79441c4cb9178eb992527ed07b7` | Actual exit 101, identical three root extension errors. The unrelated file is unchanged by this branch. Restored the feature branch and independently ran the full affected crate. Root help unit tests/full merge gate require the integration branch with its extension fix. |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` (`OPENSPEC_TELEMETRY=0`) | PASS. |
| `pwsh -NoProfile -File tools/validate-physical-adapter-policy.ps1`; `git diff --check` | PASS. Exactly one empty occurrence record for `postgres_apply/repair.rs`, prior file/fingerprint/count records unchanged; no baseline exception. |

The historical native PostgreSQL matrix (32 cases per build, index SHA-256
`62f98c7acbaf26c4bbdb74823031a9e049f794ae5cb066fed7d167c482f24879`)
is recorded at `f44c13cbb:openspec/changes/replace-native-configuration-operations/evidence/native-config-repair-20261203.md`.
It is **not** this branch's actual SQL result. The own first executor commits
the complete plan transactionally; stopping it cannot legitimately produce a
native status-200 partial state. Only a retained independently measured,
admissible immutable interrupted backup restored into a disposable target
could support that acceptance without native operations or inventing SQL
state. No such separate non-EDS/non-seeded raw capture was established in
this checkpoint. A live healthy no-op and first apply is useful regression
coverage, but cannot substitute for destructive recovery acceptance.

## Scratch ledger

Owned root `F:\ibcmd-884-sql-first-recovery`; F reserve 100 GB, C reserve
8 GB. No SQL databases, export, native binary or backup were created.
The fixtures copied into `tests\fixtures\1c-fixtures` were the smallest
pin-checked sets needed by the respective cycles (the gitlink itself was
not modified). Each temporary directory and all copied fixture contents
were removed immediately and absence verified; an empty uninitialized
gitlink directory was restored between runs. The sole owned target was
retained only for the immediate next planned test and removed when the last
cargo command finished. Concurrent independent processes explain drive
space changes unrelated to the removed bytes. Free bytes are C/F.

| Cycle | Removed resources (all absent; bytes) | Free before cycle | Free after cleanup |
|---|---|---:|---:|
| RED | `red-temp` empty; 4 pinned XML 17,522; retained target 901,882,448 for GREEN | 26,310,209,536 / 250,322,546,688 | 26,318,528,512 / 251,966,922,752 |
| Narrow GREEN | `green-temp` empty; 4 XML 17,522; retained target 902,066,004 | 25,826,988,032 / 253,610,983,424 | 25,584,988,160 / 253,610,749,952 |
| PG owner + recovery tests | `green-temp` empty; 4 XML 17,522; retained target 966,767,285 | 25,352,585,216 / 252,435,972,096 | 25,351,409,664 / 252,095,565,824 |
| Seed/index controls and clippy | `green-temp` empty; 6 XML 21,963; retained target 1,113,324,364 | 24,866,865,152 / 253,167,652,864 | 24,637,071,360 / 253,020,479,488 |
| Affected check (root failure) | `gate-temp` empty; 170 pinned files 529,184; retained target 1,420,944,199 | 24,633,724,928 / 253,018,738,688 | 24,637,935,616 / 252,613,455,872 |
| Full affected crate | `gate-temp` empty; 170 pinned files 529,184; retained target 1,582,163,924 | 24,638,128,128 / 252,486,426,624 | 24,639,606,784 / 252,325,969,920 |
| Final clippy/fmt | `review-temp` empty; no fixture copy; retained target 1,582,163,932 | 24,636,583,936 / 252,325,900,288 | 24,636,059,648 / 252,325,720,064 |
| Reproduce root failure on exact base | `base-temp` empty; no fixture copy; target 1,581,985,505 used for base replay | 24,634,929,152 / 252,325,568,512 | 24,602,742,784 / 251,746,078,720 |
| Target release (no matching owned active process/reparse points) | `target` 1,581,985,505; absent | 24,565,407,744 / 251,758,198,784 | 24,636,559,360 / 253,243,424,768 |
| OpenSpec/policy | `spec-temp` 1,474,086 (npm-local logs and scratch); absent | 24,635,695,104 / 253,206,294,528 | 24,635,424,768 / 252,995,514,368 |

Only the branch's Git commits and this compact evidence are retained.
Final owned worktree removal is checked after this evidence commit.
