# File multi-table publication: first increment verification

Verified on Windows on 2026-12-01. Production source:
`3211a468793bdb5483c6270ca6c9fbf171494a34`, based on v0.7.0
`babf7c6a0d720a6daff2d1c4721040f5acdb504c`.

## Implemented behavior

`WriteSession::replace_tables` and `replace_tables_guarded` replace the
requested CONFIG-family tables in one work copy, verify them after the last
write, and publish one file generation with one complete pre-batch backup.
Existing single-table calls use the same path. No external executable is
needed by these storage operations.

Five new tests cover multi-table publication, a failure in a later target,
final-guard refusal, invalid target sets, and growth of all six tables
followed by shrinking two. They compare complete rows/indexes, unchanged
unrequested tables and complete original/backup file bytes where applicable.

The failing-first test initially produced only `E0599`: `WriteSession` had
no `replace_tables` method. This demonstrates the missing API, not a claimed
runtime defect in the old single-table contract. The new error-path tests
then prove the atomic batch contract after implementation.

## Results

| Command | Result |
|---|---|
| `cargo test --locked -p ibcmd-filedb` | 56 passed, 0 failed: 33 unit, 16 native-fixture integration, 7 Windows snapshot tests |
| `cargo xtask check --base origin/master` | 4/4 passed: formatting, workspace-crate clippy, root compile check, FileDB tests |
| `cargo xtask ci` | 37/37 passed |
| `cargo test --locked --manifest-path xtask/Cargo.toml` | 7 passed, 0 failed; includes the mandatory OpenSpec-list assertion |
| `npx --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | valid |

The full CI validated the pinned corpus: 39,768 files, 250 native-proven
sets, 320 baseline files, 14,078 equality entries and 7 source probes.
Root library: 955 passed, 0 failed, 7 existing research tests ignored.
All root integration targets passed; the final temporary-directory check
was empty. No baseline, dependency, fixture pin or required check was removed.

Fresh-context independent review: **APPROVE** for this increment. The reviewer
read the committed diff/contracts and retained full-CI receipt, independently
ran `cargo xtask check --base babf7c6a0d720a6daff2d1c4721040f5acdb504c`
(4/4 including all 56 FileDB tests), the 7 xtask unit tests, strict OpenSpec
validation and diff checks. No source edits were made by the reviewer.

## Limits of this evidence

These are local Windows checks. Linux/ARM host checks and the release build,
native micro-corpus parity, SBOM and release-archive audits of the offline
matrix were not run locally. They remain in the existing GitHub checks;
the local command does not claim to replace them.

This is storage publication verification, not full File/PG apply acceptance.
The [fresh MSSQL baseline](mssql-first-apply-baseline.md) still fails its first
apply. Shared semantic planning, schemas/service state, File/PG executors and
remaining MSSQL/native-command classes stay open in #817. No new release or
milestone completion is claimed by this increment.
