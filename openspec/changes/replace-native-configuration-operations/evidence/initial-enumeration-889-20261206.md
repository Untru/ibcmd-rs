# Typed initial Enumeration records — #889

Base `c320075f86efb240cdc5df5a687863b358f37e4d` (#886), RED
`c432724a90ebe9b7bb66383df169f1859a676fdc`, initial candidate
`89660f2512e8164710637790286bf70b104ed061`, correction RED
`5672f289975bb4d8084587a4896617951417d82b`, final code
`d098f2ec890ad2ef783a18926d9c149b27347d59`. Windows and Rust 1.95.0,
locked offline debug builds, three jobs, debug information disabled.
The [design](../design-first-enumeration-889.md) binds the original native
File/SQL and planner receipts by their historical hashes. Those receipts
are not a fresh native reference result for this commit. No live SQL, native
executable, external source tool, authorization change or new dependency
was used in the current checks.

## Red, actual File publication and targeted checks

The RED test stages and exports the compact mixed ordinary configuration
with an empty Enumeration and a three-value Enumeration. On the base it
fails at the own apply command (exit -1): `first-application schema/service
generation for Enum is not implemented`. This is the intended missing
capability, rather than a source/fixture setup failure.

Final GREEN on the same actual File route covers 8.3.27.2214 and
8.5.1.1529. The XML and archive branches both produce the exact two
Enumeration relations after the Catalog and Document root allocations;
the three values have independently expected nontrivial native reference
octets, ordinal 0/1/2 in the descriptor order, nonnullable binary(16) and
numeric(10,0) fields and the two unique keys (ID, and EnumOrder followed
by ID). Each of the six live index entries is checked. The unrelated
application record/index, initial backup, prepared/exported metadata and
the repeat state are retained. Own CF save/load/apply yields the same
configuration tree (except ConfigDumpInfo) and DBNames/all 16 cache
payloads as XML. The first GREEN attempt reached actual physical index
verification and found six entries, correcting the test's original
three-entry count expectation; `verify_table_indexes` counts each index's
entries, not just records. The full actual rerun passed.

The shared model rejects a substituted table or changed index/column
definition, invalid precision/type/key and duplicate groups or values.
The bootstrap tests exercise enum-only and mixed owners including earlier
declared members, invalid counts, duplicate/nil/owner-alias identities,
adopted or wrong revision records and unknown assets. The native XDTO
value-type digest retained in the historical test is checked as a complete
service payload, not regenerated from the candidate output.

## Synthetic SQL evidence

The PostgreSQL loopback wire peer drives the actual own first executor on
both profiles. Fourteen profile/case combinations cover the typed
generation's real CREATE/ALTER/INSERT order, both index definitions,
parameter bytes and ordinal values, receipt for each INSERT, full held
postimage, immutable typed-seed artifact, preserved unrelated data and
repeated empty-stage no-op. Rehearsal, wrong INSERT count, missing, changed
and extra seed rows and a COMMIT acknowledged as ROLLBACK all leave the
durable preimage and relation inventory intact. Changed/missing/extra
postimages and bad DML receipts trigger rollback; a failed completion
keeps the attempted-commit preimage artifact as required by the original
contract. These checks execute on a synthetic loopback peer, not a real
PostgreSQL engine.

The SQL Server synthetic first-route planner exercises both exact
profiles in commit and rehearsal modes. The output contains two exact
created relations and the three descriptor-ordered typed DML values;
all new rows are checked by a real aggregate-count assignment on a
table-exclusive lock and complete typed multiplicities before COMMIT or
ROLLBACK, with `EXPAND VIEWS` and ordinary target definition proof. A
substituted typed index is rejected before SQL generation; the seeded
manifest records the exact bound groups without manufacturing an
executable post-commit inverse. The empty-stage mock returns no script.
This is a SQL rendering/route test, not a live SQL transaction result.

The current first-publication StageIdentity is untouched; the grouped
repair increment still refuses any populated pending relation until its
separate typed recovery proof exists. The historical broad MSSQL inverse
and catalog rewrite is intentionally not restored. Other generated-row
families, populated repair, extension or subsequent structural changes
and live SQL acceptance remain separate work.

| Command | Result |
|---|---|
| `cargo test --locked --offline -p ibcmd-rs --test integration file_infobase::own_file_first_enum_seeds_exact_descriptor_order_on_both_profiles --no-default-features -- --test-threads=1` | intended RED, final GREEN 1 passed (actual both profiles, 6.34s) |
| `cargo test --locked --offline --no-fail-fast -p ibcmd-config-apply -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-metadata-model -p ibcmd-1c-vocab --lib --tests enum -- --test-threads=1` | PG loopback 1 passed, 1 SQL Server artifact test passed; compiler/reader 3 passed, restructure 3 passed, engine cache 2 and bootstrap 2 passed, vocab 1 passed. The only remaining assertion failure was casing/spacing in expected native MSSQL DDL; actual renderer uses `numeric(10, 0) not null`. |
| `cargo test --locked --offline -p ibcmd-config-apply --lib first_enum_route_renders_exact_seed_dml -- --test-threads=1` | final GREEN 1 passed, 0 failed |
| `cargo fmt --all --check`, `git diff --check`, physical-adapter policy | passed; unchanged 366 previous policy records, one empty new registration, no occurrence allowances |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | passed on RED contract and final candidate |

Two earlier filtered test builds caught historical test-only API drift:
`ExportContext::from_source` is not present on this base; the fixture now
uses the explicit compatibility/name context. No production admission was
relaxed for either assertion or compilation correction.

## Additional raw owner admission proof and exact final affected gate

The valid Enum template is a positive control on both profiles. The test
`initial_enum_refuses_unconsumed_owner_slot_payloads` on correction RED
actually failed: the prior planner accepted all six combinations of
profile and unexplained trailing/reserved owner state (characteristics
`{0,{0,42}}`, standard attributes `{1,{1,0,42}}`, and a changed reserved
wrapped-header field). The XML projection did not consume those values.
The correction requires the complete measured raw empty characteristics
and standard attributes and the exact shared owner/value header framing,
using the named owner-slot inspection. It neither extends the supported
cohort nor changes the descriptor stage or SQL target guards.

- `cargo test --locked --offline -p ibcmd-restructure-engine --test bootstrap initial_enum_refuses_unconsumed_owner_slot_payloads -- --test-threads=1`: intended RED, positive fixture accepted, all six malformed payloads admitted.
- `cargo test --locked --offline --no-fail-fast -p ibcmd-restructure-engine -p ibcmd-config-apply -p ibcmd-restructure --lib --tests enum -- --test-threads=1`: GREEN, 11 tests passed (3 bootstrap, 2 engine caches, 3 restructure, 1 PG synthetic protocol, 2 MSSQL route/artifact). The synthetic MSSQL repeat is now on the exact full portable postimage, rather than replacing only its active/staged rows.
- `cargo xtask check --base c320075f86efb240cdc5df5a687863b358f37e4d --keep-going`: 10/10 steps passed on both `89660f2` and final code `d098f2e`. Final totals: 26 vocab, 304 config-apply (2 live SQL tests explicitly ignored), 91 metadata-model, 67 restructure, 203 restructure-engine (3 ignored), 136 schema, 40 actual File integration tests, all green. Workspace strict clippy, root all-target compile-check and format passed. The final File run included the exact Enum XML/CF test on both profiles. Root legacy warnings remain in the compile-checked package; this is not full merge CI.
- Physical-adapter policy guard / diff check passed after the correction; the policy baseline remains identical to the reviewed initial candidate. Strict OpenSpec validation passed again on the final code. No live SQL acceptance, native output generation or broad parent closure is claimed.

## Owned resource ledger

The dedicated isolated worktree, target directory and each `agent-tmp-*`
root are on F. Test fixtures and backups use Drop cleanup. Temporary
copies in the uninitialized submodule are from exact Git blob hashes at
pin `e059932b527bc6e7e3f33916a30c225039076588`: six descriptors total
21,963 B; nine compile/test descriptors total 32,604 B; two Enum
descriptors total 4,441 B. They are removed after each cycle, verified
absent, not committed. The target is reused only for the imminent gate.
The free-space measurements include independent agent activity on the
same volumes; reserve remained above 30 GB on C and 200 GB on F.

| Run root | Removed immediately | C free start / after cleanup | F free start / after cleanup |
|---|---|---:|---:|
| `agent-tmp-spec` | empty directory; Node compile cache disabled | 34,347,487,232 / 34,344,488,960 | 254,469,513,216 / 254,178,492,416 |
| `agent-tmp-red` | empty directory, 21,963 B copies | 34,340,294,656 / 34,332,585,984 | 254,181,371,904 / 250,405,208,064 |
| `agent-tmp-green` | empty directory, 21,963 B copies | 34,275,753,984 / 34,324,955,136 | 250,312,388,608 / 248,531,378,176 |
| `agent-tmp-green-retry` | empty directory, 21,963 B copies | 34,322,788,352 / 34,310,279,168 | 248,559,050,752 / 246,839,853,056 |
| `agent-tmp-typed-tests` | empty directory, 32,604 B copies | 34,268,090,368 / 34,309,894,144 | 246,444,343,296 / 247,469,727,744 |
| `agent-tmp-typed-retry` | empty directory, 32,604 B copies | 34,306,945,024 / 34,269,016,064 | 247,436,201,984 / 247,258,292,224 |
| `agent-tmp-typed-verify` | empty directory, 32,604 B copies | 34,304,954,368 / 34,303,582,208 | 247,218,667,520 / 246,687,784,960 |
| `agent-tmp-typed-final` | empty directory, 32,604 B copies | 34,265,296,896 / 34,297,167,872 | 246,665,519,104 / 246,600,060,928 |
| `agent-tmp-mssql-attest` | empty directory, 4,441 B copies | 34,296,225,792 / 34,295,013,376 | 246,400,741,376 / 246,401,114,112 |
| `agent-tmp-spec-final` | empty directory; Node compile cache disabled | 34,290,847,744 / 34,288,320,512 | 244,887,269,376 / 244,834,353,152 |
| `agent-tmp-xtask` | empty directory, 80,389 B / 18 copies | 34,294,861,824 / 34,235,953,152 | 246,400,372,736 / 239,644,278,784 |
| `agent-tmp-owner-red` | empty directory, 4,441 B / 2 copies | 34,230,484,992 / 34,267,086,848 | 239,690,911,744 / 239,726,333,952 |
| `agent-tmp-owner-green` | empty directory, 32,604 B / 9 copies | 34,268,921,856 / 34,228,674,560 | 239,694,790,656 / 239,355,764,736 |
| `agent-tmp-xtask-final` | empty directory, 80,389 B / 18 copies | 34,263,298,048 / 34,264,363,008 | 239,256,670,208 / 237,402,157,056 |
| `target` | 36,454 files, 14,927,975,049 B, `cargo clean --target-dir` succeeded and directory verified absent | 34,263,220,224 / 34,225,741,824 | 237,401,161,728 / 253,871,669,248 |
| `agent-tmp-spec-correction` | empty directory; Node compile cache disabled | 34,262,388,736 / 34,262,323,200 | 253,912,907,776 / 253,912,907,776 |

Build/test scratch is absent. The exact commits in the isolated local
branch retain the compact reproducible evidence; the clean disposable
worktree is to be removed on handoff.
