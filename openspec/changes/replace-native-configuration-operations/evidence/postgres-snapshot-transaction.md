# PostgreSQL snapshot and transaction owner — #817

This component prepares the own PostgreSQL apply. It does not enable the
command route, generate a complete apply plan, rebuild service caches or
prove configuration/application-data migration.

## Physical preimages

`snapshot::postgres::read` reads Config, ConfigSave, Params, Files, the sole
DBSchema row and every SchemaStorage state on a caller-owned connection.
Names explicitly cross the extension-owned mvarchar type as text. Creation
and modification values retain all six PostgreSQL microsecond digits and
their AD/BC era; non-finite timestamps are refused rather than collapsed.
Attributes retain all int4 bits: `-1` and `65535` are distinct physical
preimages. No timestamp is replaced with the current time.

`LockedSnapshot::begin_with_lockset` accepts the plan's previously discovered
application relations alongside the six core inputs. It validates names
against the server's identifier bound, quotes them, deduplicates/folds their
native names and locks them in sorted order. The capability query runs
outside BEGIN. Every declared relation is locked before the first SELECT
inside the serializable transaction. This ordering matters because a later
lock does not refresh an existing MVCC snapshot. The server behavior is
documented in [PostgreSQL LOCK](https://www.postgresql.org/docs/17/sql-lock.html).

`locked_relations` and `require_locked` let the executor verify its scope.
The six-table `begin` wrapper is explicitly metadata-only; an application
executor cannot use it as evidence that its data tables were protected.
The executor must also validate application-table/data preimages and supply
its actual postconditions before committing.

## Protocol and failure ownership

The client validates the I/T/E ReadyForQuery payload centrally, including
authentication, simple/extended queries and COPY completion/error draining.
An unfinished, undrained or disconnected session has unknown state.
These flags come from the backend protocol, not SQL-text inference. See
[PostgreSQL message formats](https://www.postgresql.org/docs/17/protocol-message-formats.html).

The failing-first test showed that the old login accepted a malformed
ReadyForQuery status. The new protocol tests also distinguish COMMIT from
the ROLLBACK completion returned for an aborted transaction. Idle state
alone is not commit evidence. The transaction owner checks active state
before and after its postcondition callback and requires actual COMMIT
acknowledgement. Error/cancellation/unwind paths roll back; an undrained
callback panic closes the connection so the server aborts it.

## Real disposable-clone checks

The live suite ran on PostgreSQL **18.1-2.1C**, separately against clones of
the synthetic native **8.3.27.2214** and **8.5.1.1150** results described in
the schema-rendering receipt. The executable ran with **empty PATH**.
Neither candidate reader nor transaction owner invokes a platform process.

Each run refused **16 physical preimage changes**: Config name/part,
attributes, both timestamps, declared length and payload; new Params and
ConfigSave rows; Files attributes; DBSchema bytes; SchemaStorage status,
current/created/dropped schema bytes and an extra schema row. After each
unpublished transaction, the complete six-table snapshot fingerprint
matched its baseline.

Both runs also passed:

- postcondition refusal and cooperative cancellation after mutations;
- panic during verification and panic during an undrained row callback;
- rejection of nested ownership without aborting the caller's transaction;
- SQL transaction failure, explicit disconnect and competing-writer locks;
- an application writer holding a declared table causes initial lock refusal;
  after its commit, a full-lock retry reads its latest committed value;
- a checked no-op commit and removal of the live suite's temporary table.

The two expected caught-panic messages appear in the logs; both tests ended
with `1 passed, 0 failed` (4.65 s and 5.02 s in the final runs).

The live test is opt-in and ignored in the ordinary portable lane because
it writes to an explicitly selected disposable clone:

```text
IBCMD_RS_PG_TEST_SERVER=<loopback host/port>
IBCMD_RS_PG_TEST_DATABASE=<disposable clone>
IBCMD_RS_PG_TEST_USER=<test role>
cargo test --locked -p ibcmd-config-apply --test postgres_snapshot_live -- --ignored --nocapture
```

For the empty-PATH measurement the test was first compiled with `--no-run`,
then its exact Cargo-reported executable was started with PATH empty.

## Unicode text bounds

Real 1C mchar-extension casts confirm that `mchar(1)` and `mvarchar(1)`
preserve a supplementary Unicode character such as 😀. `mchar(2)` pads it
with one space; `mvarchar(2)` preserves `😀a`. A combining character counts
separately. Explicit casts of excess input truncate it; therefore the
renderer validates scalar-character bounds before SQL and rejects `😀a`,
`e` plus combining accent, `ab` and `a ` for a one-character column.
The live suite checks positive values and padding on both clones, and
unit tests check the corresponding rejection cases. This proves the
PostgreSQL extension's character rule, not UTF-16 limits on other backends.

## Verification scope

- PostgreSQL protocol unit tests: **15 passed**.
- SQL client library: **36 passed**.
- Config-apply library: **212 passed**, including the three new PG tests
  and existing MSSQL/dynamic/restructuring regressions.
- Shared snapshot integration suite: **11 passed**.
- PostgreSQL renderer unit subset: **7 passed**.
- Live snapshot/transaction suite: **one passed on each of the two clones**.
- Clippy for `ibcmd-postgres`, `ibcmd-sql`, `ibcmd-config-apply`, all targets,
  warnings denied: passed.
- Strict OpenSpec validation: passed.

The new guarded PG snapshot file has zero policy-scanner occurrences. Its
empty inventory registration is left for the parent's independent review;
this worktree also predates the parent's registration of the two MSSQL
snapshot files. The physical guard must pass after those reviewed entries
are integrated, and the full parent `cargo xtask ci` remains required.
No dependency, vendor, source-fixture submodule or mandatory check changed.
