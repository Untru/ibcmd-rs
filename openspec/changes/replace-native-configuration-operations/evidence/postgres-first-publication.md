# PostgreSQL own first publication

This increment connects `infobase config apply --dbms=PostgreSQL` to the
portable first-publication planner and a PostgreSQL executor. No subprocess,
native `ibcmd`, SQL command-line client, T-SQL translation or new dependency
is used in this route.

## Physical publication and recovery

The executor discovers the full public relation inventory before BEGIN,
locks all existing tables before its first snapshot SELECT, checks the
inventory and exact physical configuration layout, and binds all four
configuration rowsets and both schema tables. Extension registries/CAS must
be empty for this first-publication path. Other service/application tables
are preserved with their complete definitions and streamed row-multiset
digests, including year-offset state. Publication timestamps come from the
locked PostgreSQL connection, retaining its own stored representation.

One owned transaction creates typed application tables and indexes, writes
all planned configuration/service/schema rows, checks the complete output,
and verifies preserved state before COMMIT. Rehearsal executes the same plan
and checks, then rolls back. The adapter requires authoritative protocol
transaction state and the actual COMMIT command tag.

A fresh immutable recovery directory contains exact binary preimages in
`rows.pack`, checked range/digest references and a manifest written and
synced before mutation. A separately sealed postimage binds created tables.
Recovery checks the current configuration, preserved tables and created
table definitions/data under locks before restoring anything. Changed
postimages, new application records and damaged packs are refused. Recovery
also runs transactionally; no partial restoration survives an SQL failure.

The created-table recovery test first failed because its sealed state used
a logical mixed-case name while its manifest used the actual lowercase
PostgreSQL relation. The writer now stores the actual physical name.

## Candidate evidence

All candidate executables ran with an empty PATH against disposable local
PostgreSQL 18.1-2.1C databases. No native oracle was launched for these runs.
Input configurations are existing public/generated synthetic fixtures, not
copied objects from a typical application.

| Source | Profile | Exported files | Missing / extra / changed | Created tables |
| --- | --- | ---: | --- | ---: |
| Empty configuration and language | 8.3.27.2214 | 3 | 0 / 0 / 0 | 0 |
| Common module and language | 8.5.1.1150 | 5 | 0 / 0 / 0 | 0 |
| Two catalogs, document, module and language | 8.3.27.2214 | 8 | 0 / 0 / 0 | 3 |
| Two catalogs, document, module and language | 8.5.1.1150 | 8 | 0 / 0 / 0 | 3 |

Each CLI case ran own create, import, export-before, apply, export-after
and repeat. Before/after exports compare every file, including
`ConfigDumpInfo.xml`; repeat reports a checked no-op. The private immutable
CLI manifest records executable/source identities and every file digest.

The opt-in live test `postgres_first_live` additionally exercises rehearsal,
real server constraint failure after configuration writes, postimage drift,
corrupt recovery pack refusal, new application record refusal, actual SQL
failure during recovery and exact final restoration. Tests use explicit
disposable targets; normal crate tests do not connect to an arbitrary server.

## Policy review

Only three new production files are registered. `postgres_apply.rs` has no
scanner occurrences. `physical.rs` records one comparison of PostgreSQL
`attstorage` with `p`, the native fixed-binary PLAIN storage rule.
`recovery.rs` records one exact comparison with the adapter's own versioned
artifact format. These are backend/format validation, not object-name
exceptions. Previous baseline entries are unchanged; the separately reviewed
shared bootstrap policy remains intact.

## Remaining acceptance

This is first publication, not complete #817 acceptance. Existing
configuration changes, data-bearing restructuring, dynamic update,
extension publication and full application startup/corpus verification
remain open. The CLI refuses unsupported modes explicitly and never runs
the native platform as a fallback. PostgreSQL `--recovery-backup` does not
silently acquire SQL Server BACKUP semantics: own exact artifacts are always
written under `--data/config-apply-recovery` (or the documented temp default).

The shared planner's File snapshot/storage dependency is integrated from its
separately reviewed implementation, so the isolated PG worktree also checks
the shared kernel tests and complete policy inventory. No old baseline
record was removed to work around that dependency.

## Local checks

- `cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings`:
  passed.
- `cargo test --locked -p ibcmd-config-apply`: 235 passed, zero failed;
  both explicit live entrypoints are opt-in and run separately.
- `postgres_first_live` executable with empty PATH: four disposable
  first-publication cases passed, including exact recovery and actual
  publication/recovery SQL errors.
- `tools/validate-physical-adapter-policy.ps1`: passed with the previous
  inventory preserved and only the reviewed new PG registrations.
- Root `cargo build --locked -p ibcmd-rs --bin ibcmd-rs
  --no-default-features`: passed. Four actual CLI cycles are recorded above;
  missing-target and dynamic-force refusals were also checked.

The combined `cargo xtask ci` merge gate and fresh-context review remain
integration work in the parent tree; this increment does not mark the
overall issue or its later change-application tasks complete.
