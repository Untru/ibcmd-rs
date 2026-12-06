# PostgreSQL snapshot and transaction owner — #817

This component prepares the own PostgreSQL apply. It does not enable the
command route, generate a complete apply plan, rebuild service caches or
prove configuration/application-data migration.

The original live measurements below belong to historical commit
`cdc8f4b55251bb383ccc97c9f81f2b416c11c7f2`. The scoped recovery for #865
preserves those historical results; updated receipt, lock-name and cleanup
semantics and freshly run offline verification are recorded at the end.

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

## Scoped recovery and integrity corrections (#865)

Base `b36b0ac91969b2c6b9ce4a5a6a2ae71814544b1a`, tree
`03fc3dbc40e06e4bcd5cdff993c8b80f2e29fa1f`. The historical `cdc8f4b55`
increment applies without replacing the corrected #861 renderer. Recover
the self-contained exact physical relation names and complete inventory
check from `4f15bc1fb53e0efa4e5e7bd3f8710eeb213fa009`, and the public locked
table visibility refusal from `c4b8a0612f6f9c3922f34b4a0e9f492ac095f7be`.
Do not take the subsequent apply executor or catalog/private-generation
lock APIs into this bounded component. The latter are needed for broader
physical publication requirements and remain separate.

The current lock set retains exact catalog case, uses `ONLY` for each
declared relation and checks its complete public inventory when requested.
The authoritative flags in [`pg_class`](https://www.postgresql.org/docs/17/catalog-pg-class.html)
are checked under the locks: an ordinary locked relation with row-level
protection enabled or forced is refused, not queried as if its visible rows
were the full set. Catalog relations and builtin functions use explicit
`pg_catalog` qualification rather than relying on the session's search
path. No privilege or row-protection setting is changed.

BEGIN cleanup ownership begins before transmitting the command. The public
snapshot helper verifies the initial and final transaction status of **each**
read, and the extended-protocol completion tag must be exactly `SELECT n`
for the number of decoded rows. The capability query occurs outside BEGIN.
BEGIN, LOCK TABLE, COMMIT and ROLLBACK require a matching unique command tag,
no rows and the expected I/T status. Unconfirmed open transactions roll
back only on a matching acknowledgment; lost or undrained sessions close
without sending another command into an unfinished response. A failed
preimage check also prevents subsequent publication on the same owner.
The existing generic affected-row count API remains available unchanged
for valid queries, while a separate receipt-bearing API supplies the exact
tag alongside the count. The backend protocol is documented in
[Message Formats](https://www.postgresql.org/docs/17/protocol-message-formats.html).

Failing-first results:

| Command (with `--locked --offline`) | Result before correction |
| --- | --- |
| `cargo test -p ibcmd-postgres --lib login_refuses_malformed_ready_for_query_status -- --test-threads=1` | Exact base plus unchanged historical test: 0 passed, 1 failed, malformed ReadyForQuery admitted. |
| `cargo test -p ibcmd-config-apply --test postgres_snapshot_protocol -- --test-threads=1` | After the historical recovery, before the integrity fixes: 1 passed, 9 failed: missing/wrong lock and snapshot receipts, identifier-bound receipt, row-protection admission, case aliasing, undrained BEGIN and continued reads after lost transaction. |
| `cargo test -p ibcmd-config-apply --test postgres_snapshot_protocol authoritative_snapshot_uses_explicit_system_catalog_and_builtins -- --test-threads=1` | 0 passed, 1 failed before explicit catalog qualification: the capability query lacked `pg_catalog.current_setting`. |

Current offline verification uses a synthetic loopback protocol fixture,
one session per case, no real database and no platform executable. The
15-test protocol suite checks the nine rejected cases, explicit catalog
qualification, positive exact-case
and full-inventory snapshots, physical attribute drift and irrevocable
preimage refusal, exact commit and ROLLBACK-on-COMMIT response, nested
ownership, verification/cancellation/panic, and unconfirmed rollback or
undrained callback disconnection. It observes refusal before any later
read and exact rollback receipt, not merely a final error.

The optional historical live test still requires explicit local disposable
database variables. It further restricts the target to loopback, rejects
system database names, allocates a unique bounded relation name and checks
its removal with a catalog lookup, with best-effort cleanup on unwinding.
Those variables were absent in this recovery environment; no database was
opened or mutated, and no fresh live measurements are claimed.

The policy scan was used to verify precisely zero occurrences for the new
`snapshot/postgres.rs` module. Only its empty inventory entry is registered;
all prior allowances and files remain byte-for-byte unchanged. The complete
parent apply, independent review and integrated CI remain separate gates.

| Scoped gate | Result |
| --- | --- |
| `cargo test --locked --offline -p ibcmd-postgres -p ibcmd-sql -p ibcmd-config-apply --lib -- --test-threads=1` | 17 PostgreSQL transport, 41 SQL, 212 apply tests passed; no failures or ignored cases. |
| `cargo test --locked --offline -p ibcmd-config-apply --test postgres_snapshot_protocol -- --test-threads=1` | 15 passed, 0 failed. |
| `cargo test --locked --offline -p ibcmd-config-apply --test snapshot -- --test-threads=1` | 12 passed, 0 failed. |
| `cargo test --locked --offline -p ibcmd-restructure --all-targets -- --test-threads=1` | 47 passed, 0 failed; inspection example compiles. |
| `cargo test --locked --offline -p ibcmd-config-apply --test postgres_snapshot_live --no-run` | Compiles only; not executed. |
| OpenSpec 1.6.0 `validate replace-native-configuration-operations --strict --no-interactive` | Pass (the exact cached CI version). |
| `cargo fmt --all --check` and `tools/validate-physical-adapter-policy.ps1` | Pass; one approved empty policy inventory entry, no prior allowances changed. |
| `cargo clippy --locked --offline -p ibcmd-postgres -p ibcmd-sql -p ibcmd-config-apply --all-targets --no-deps -- -D warnings` | Pass on all directly changed transport, SQL and apply targets, including the compiled live test. |

The dependency-inclusive `cargo clippy --locked --offline -p ibcmd-postgres
-p ibcmd-sql -p ibcmd-config-apply --all-targets -- -D warnings` is blocked
by the two existing `clippy::nonminimal_bool` warnings at
`crates/ibcmd-xml/src/source_defaults/structural_forms.rs:365,368`.
Reproduced independently on the exact base `b36b0ac9` with
`cargo clippy --locked --offline -p ibcmd-xml --lib -- -D warnings`.
No unrelated XML source or lint policy was changed. The inherited blocker
still needs resolution in integrated CI.

## Independent review: continuity of transaction ownership (#865)

Base `a7f675b0e0f2e077215c79c3f977024c95f0806d`. A ReadyForQuery `T`
receipt establishes an active block, not that the block still belongs to
the owner of the original snapshot. The client now retains an opaque,
process-unique lifecycle marker in a drained active or failed block. It is
unchanged by ordinary reads, DML, COPY and a failure within that block;
every observed transaction lifecycle completion invalidates it, even if
the final ready state remains active. Idle or undrained/disconnected state
does not expose a marker. The marker is not a database XID, credential,
server-side lock or externally supplied token; no wire command or
authentication change is needed.

The snapshot owner binds the marker immediately after confirmed BEGIN,
rechecks it with its lock and SELECT receipts and precondition/postcondition
checks, and refuses certification if continuity is lost. A known open
original transaction can still be rolled back; on a marker mismatch the
session closes instead of using its lock assertions in a different
transaction. Generic queries preserve their prior behavior. PostgreSQL's
[command-tag implementation](https://doxygen.postgresql.org/utility_8c_source.html)
maps ROLLBACK and ROLLBACK TO SAVEPOINT to the same completion tag. An
owned apply therefore treats that receipt conservatively as a lost trust
in continuity. The executor remains a trusted caller that must leave
transaction control to its owner; this check cannot undo an earlier
direct commit by a caller that violates the contract.

RED on exact base plus the four new integration tests:

```text
cargo test --locked --offline -p ibcmd-config-apply --test postgres_snapshot_protocol owner_continuity_ -- --test-threads=1
```

1 passed, 3 failed: normal preimage and verification reads worked, but
the owner accepted a new transaction after a normal rollback/begin
sequence inside verification, before a preimage check, and after a chained
completion. All cases are isolated ordinary lifecycle receipts in a
synthetic loopback test, with no database or actual data writes. The
transport tests separately cover new markers across sessions, simple and
extended completions, failed blocks, both COPY streams, undrained state
and generic savepoint rollback behavior.

| Scoped gate after correction | Result |
| --- | --- |
| `cargo test --locked --offline -p ibcmd-config-apply --test postgres_snapshot_protocol -- --test-threads=1` | 19 passed, 0 failed. |
| `cargo test --locked --offline -p ibcmd-postgres -p ibcmd-sql --lib -- --test-threads=1` | 19 transport, 41 SQL tests passed; no failures or ignored cases. |
| `cargo test --locked --offline -p ibcmd-config-apply --lib snapshot:: -- --test-threads=1` | 5 passed, 0 failed. |
| `cargo test --locked --offline -p ibcmd-config-apply --test snapshot -- --test-threads=1` | 12 passed, 0 failed. |
| `cargo fmt --all --check`, physical-adapter policy, strict OpenSpec 1.6.0, `git diff --check` | All pass, unchanged policy baseline. |
| `cargo clippy --locked --offline -p ibcmd-postgres -p ibcmd-sql -p ibcmd-config-apply --all-targets --no-deps -- -D warnings` | Pass. |

No live clone or platform tool was used. The inherited dependency-inclusive
XML lint blocker established in the previous section is unchanged; full
integrated CI and the remaining PostgreSQL apply executor are separate.
