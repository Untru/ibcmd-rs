# PostgreSQL export query extraction — #874

The extraction integrates the already reviewed query routes from `e4f2763ff`,
`2efe3c644`, `e93a51a71` and the empty-inventory correction on the foundation
`2916baf1f`. The preceding historical evidence files remain historical, not
claims that their commands ran against this extraction.

The public CLI regression for a valid PostgreSQL query was first run against
the unmodified foundation with the recovered test. It exited 1 because the
previous route explicitly refused PostgreSQL before opening a data connection:

```
cargo test --locked --offline -p ibcmd-rs --test integration native_export_commands::postgres_query_routes_reuse_the_native_inventory_and_selected_tree --no-default-features
```

The implementation retains one transient read-only snapshot through the
implicit format probe, inventory and selected-object generation. Both explicit
profiles are exercised without native tools. The reader also validates the
physical part totals, staged-name census, statement receipts and transaction
identity. Catalog preflight occurs before BEGIN; `LOCK TABLE ONLY` precedes
the first held MVCC read, which must confirm the same ordinary relation OIDs.
As with a named PostgreSQL LOCK, a concurrent DDL name replacement between
preflight and lock may transiently acquire a lock on a replacement before
refusal. No rows or output from a changed OID are published.

The component run required the one compile-time fixture `Rights.xml` from the
pinned `1c-fixtures` tree `e059932b527bc6e7e3f33916a30c225039076588`
(`b32193a618153c10b5d339ee83bc74c19d52e5a6`, 1332 bytes). No full fixture
checkout, new database, native binary or live PostgreSQL connection was used.

| Command | Result |
| --- | --- |
| `cargo test --locked --offline -p ibcmd-dump --lib postgres_infobase::tests` | 24 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-postgres --lib` | 19 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-rs --test integration native_export_commands:: --no-default-features -- --test-threads=2` | 35 passed, 0 failed (9 PostgreSQL tests and 26 existing native-query controls) |
| `cargo clippy --locked --offline -p ibcmd-dump -p ibcmd-postgres --no-deps --lib -- -D warnings` | pass |
| `cargo fmt --all --check` | pass |
| `git diff --cached --check` | pass |
| `tools/validate-physical-adapter-policy.ps1 -RepositoryRoot .` | pass, unchanged baseline |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | pass |

The first focused 9-test CLI run passed eight tests. The new ordinary
8.3.27 implicit-profile replay returned success and the documented format
fallback warning, which the test's generic success helper rejected. The
corrected test explicitly requires that warning and compares the inventory,
status and selected-object bytes with the same File snapshot. The subsequent
35-test run passed. The 8.5.1 replay additionally compares the saved clean-room
native inventory and object tree. The existing active-versus-complete-stage,
empty-versus-incomplete-root and exact-selection tests pass. New controls
reject a NULL payload, mismatched physical byte length, missing logical
bytes, inconsistent multipart totals, incorrect prepared-name census,
unconfirmed receipts, nonordinary relation preflight and changed locked OID.

Live disposable PostgreSQL acceptance on 8.3.27.2214 and 8.5.1.1529 is still
required. A live service was not configured in this environment and a prior
isolated-cluster attempt was denied before execution; no attempt was made to
bypass or retry that boundary. Synthetic wire replay is not a claim of
physical database parity or full #817 acceptance.
