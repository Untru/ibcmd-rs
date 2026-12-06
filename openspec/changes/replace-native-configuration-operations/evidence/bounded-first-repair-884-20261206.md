# Interrupted first-publication repair — bounded #884 increment

Base `e205825527fbbe22e74d1a92a1b53fe5d7938e05`. Windows, Rust 1.95.0,
locked offline builds, three jobs, debug info disabled. This recovers the
File empty-pending first-publication slice, plus settled-only SQL no-ops.
See [design](../design-portable-config-repair.md) for the exact historical
commits, frozen replay receipts and unported seed/catalog dependencies.
No native program, live SQL operation, credentials, permission changes or
new dependency were used. SQL protocol evidence is synthetic only. #884
remains open.

## Red/green and scoped acceptance

With the new integration control and the base production implementation,
the test constructed the prepared File generation but `infobase config
repair` exited 1 as an unsupported command. Before that RED, the fixture's
case-sensitive native table-name lookup had failed; fixing the fixture
lookup, not the production route, exposed the intended unsupported-command
failure.

The final File control independently builds a compact Catalog/Document
preparation on each exact profile (8.3.27.2214 and 8.5.1.1529). It builds an
own-applied donor and derives the pending physical relation definitions
and pending mobile generation. This constructs an actual compact File
infobase of the measured interruption shape, not a newly measured native
interruption. It checks all six mode combinations on the status-100 image,
then status 200 rollback, retained exact Config, ConfigSave, DBSchema,
Params and Files preimages, retained SchemaStorage fields other than the
two restored markers, an own apply and physical readback, the same version
rows and equivalent export tree as the donor (except ConfigDumpInfo), and
byte-identical repeated repair. It also checks the settled absent-descriptor
no-op and refusal without changing the image or backup for malformed
deleted rows, a dynamic marker, altered clone headers, malformed pending
mobile clock, later status, an unknown NG relation and a populated NG
relation. An earlier broad run failed only at the populated NG fixture's
invalid empty indexed string; with a valid nonempty value, the final run
exercised rejection of a genuinely populated relation.

The settled-only MSSQL mock verifies that the six core table locks are
included in one dedicated work transaction, that visibility and ordinary
storage checks bracket the full preimage guard, that failed precommit or
missing commit receipts refuse, and that interrupted state cannot dispatch
work. The PostgreSQL loopback peer checks the complete inventory/held
snapshot, retained postimage, actual completion command tag and rollback
on interrupted or changed state. These tests are not database-engine
acceptance.

| Command (add `--locked --offline` where applicable) | Result |
|---|---|
| `cargo test -p ibcmd-rs --test integration file_infobase::repair_resumes_measured_empty_first_file_generation_on_both_profiles --no-default-features -- --test-threads=1` | RED unsupported; initial GREEN 1/1 before strengthening |
| `cargo test -p ibcmd-rs --test integration file_infobase:: --no-default-features -- --test-threads=1` | Final GREEN **37 passed**, 0 failed (38.29s) |
| `cargo test -p ibcmd-config-apply --lib --test postgres_snapshot_protocol repair -- --test-threads=1` | 3 shared/MSSQL unit, 1 PostgreSQL loopback test passed |
| `cargo clippy -p ibcmd-config-apply -p ibcmd-filedb -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-schema --all-targets -- -D warnings` | Passed |
| `cargo test -p ibcmd-rs --lib --test integration dropin --no-default-features -- --test-threads=1` | **86 unit + 19 drop-in process** tests passed |
| Strict OpenSpec validation (`@fission-ai/openspec@1.6.0`, offline) | Passed |
| `pwsh -NoProfile -File tools/validate-physical-adapter-policy.ps1 -RepositoryRoot .` | Passed; previous 363 policy entries unchanged, three new empty module registrations |
| `git diff --check` | Passed |
| `cargo xtask check --base e205825527fbbe22e74d1a92a1b53fe5d7938e05 --keep-going` | **9/9 gates**: format, workspace crate clippy `-D warnings`, root all-target check, and all affected tests |

Exact affected test receipts: `ibcmd-config-apply` 298 passed (2 explicit
live PostgreSQL ignores), `ibcmd-filedb` 73 passed, `ibcmd-restructure` 59
passed, `ibcmd-restructure-engine` 193 passed (3 explicit historical lab
ignores), `ibcmd-schema` 136 passed, combined root `dropin_cli::` and
`file_infobase::` suites 56 passed. Total 815 passed, 0 failed, 5 ignored;
the separate root drop-in unit run adds 86 passed. The full PR/release CI
gate is still a subsequent integrated-candidate gate.

All fixture fragments were byte-for-byte checked against Git objects at
the existing pinned fixture commit `e059932b527bc6e7e3f33916a30c225039076588`;
no regenerated source or native data was imported. Small generated File
fixtures and backups are created under the exclusive test temporary root,
removed by test Drop, and their absence verified after the process. The
temporary copies under the otherwise uninitialized fixture submodule are
removed after every cycle. The four existing Catalog/Document descriptors
total 17,522 bytes; adding the compile-time Rights.xml fragment gives
18,854 bytes. The dedicated target is reused only for the immediate next
gate, not shared with another agent.

## Resource ledger

The exclusive scratch and target roots are under the unique issue-884
worktree. Before each Cargo run the free-space reserve was more than
200 GB on F and 30 GB on C. The root of each generated test fixture was
removed by Drop; the remaining empty temporary root (including any empty
`ibcmd-rs` child) and only the checked temporary fixture copies were
removed immediately after each run. Every deletion below was followed by
an absence check. Free-byte measurements include activity from independent
worktrees on those volumes.

| Exclusive run root | Temporary resources removed | C free: run start / after cleanup | F free: run start / after cleanup |
|---|---|---:|---:|
| `agent-tmp-red` | empty directory, 17,522 B fixture copies | 34,471,563,264 / 34,458,832,896 | 248,824,287,232 / 244,017,680,384 |
| `agent-tmp-red-retry` | empty directory, 17,522 B copies | 34,383,089,664 / 34,453,647,360 | 244,017,483,776 / 243,902,930,944 |
| `agent-tmp-green` | empty directory, 17,522 B copies | 34,401,796,096 / 34,402,271,232 | 246,619,361,280 / 245,183,336,448 |
| `agent-tmp-sql` | empty directory | 34,434,691,072 / 34,427,285,504 | 251,366,674,432 / 249,823,768,576 |
| `agent-tmp-file-final` | empty directory, 17,522 B copies | 34,365,816,832 / 34,381,193,216 | 249,812,180,992 / 248,823,955,456 |
| `agent-tmp-file-retry` | empty directory, 17,522 B copies | output truncated; cleanup 34,300,362,752 / 34,300,297,216 | output truncated; cleanup 248,086,319,104 / 248,086,355,968 |
| `agent-tmp-file-attest` | empty directory, 17,522 B copies | 34,360,201,216 / 34,373,730,304 | 248,086,241,280 / 248,086,114,304 |
| `agent-tmp-clippy` | empty directory, 18,854 B copies | 34,373,189,632 / 34,348,781,568 | 248,086,093,824 / 247,460,245,504 |
| `agent-tmp-dropin-cli` | empty directory (invalid separate test-target name; no test process began) | 34,366,947,328 / 34,366,607,360 | 247,559,512,064 / 247,500,656,640 |
| `agent-tmp-dropin` | empty directory, 18,854 B copies | 34,366,484,480 / 34,366,705,664 | 247,383,789,568 / 246,620,246,016 |
| `agent-tmp-spec-gates` | 572 Node compile-cache files, 1,472,664 B | 34,324,959,232 / 34,360,619,008 | 243,899,031,552 / 243,188,264,960 |
| `agent-tmp-xtask` | empty directory, seven exact pinned descriptor/Rights copies (28,163 B, including both `CovUseStandardCommands_false.xml` references) | 34,359,861,248 / 34,364,125,184 | 246,153,596,928 / 240,628,940,800 |
| `target` after final gate | 28,812 files, 12,845,753,676 B; `cargo clean --target-dir` reported 12.0 GiB, target absence confirmed | 34,360,975,360 / 34,323,910,656 | 240,432,992,256 / 252,225,626,112 |

The File retry's process result was not available after output truncation;
its scratch was absent/empty and safely removed before a wholly separate
attestation run. The final 37/37 claim is based on the latter, confirmed
exit-zero receipt, not on the retry's inferred outcome.
