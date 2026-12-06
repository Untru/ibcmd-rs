# PostgreSQL export query snapshot receipts (#817)

The PostgreSQL `info`, `status` and `objects` routes must not publish an
inventory or retain a compatibility probe unless the selected read-only
transaction has been established, held and completed. The common snapshot
reader formerly discarded the command completion tags. PostgreSQL can return
the ROLLBACK tag in response to COMMIT without an error; reaching Idle alone
does not establish a successful commit. This is the same transaction receipt
distinction already used by the data-separation query and the existing
PostgreSQL client's `TransactionCommand` API.

Require exact BEGIN + InTransaction, retained transaction status around the
protection, catalog and row queries, and exact COMMIT + Idle before returning
the rows. On failure, roll back a known open/failed transaction, verify that
receipt, and close an undrained/unconfirmed session. The existing main-stage
selection, dialect inference, selected-object resolution, and nonmutating
read-only SQL statements are not changed. Stored-only save alone still reads
and locks CONFIG, not CONFIGSAVE.

## Permanent regression and scoped verification

Base `ea139c415f1ccde3cad57d35823c2876397bc4e1`, with only the new component
tests applied before the implementation:

```text
cargo test --locked --offline -p ibcmd-dump --lib postgres_snapshot_requires_verified -- --test-threads=1
```

RED: 0 passed, 3 failed. The assertions showed that an idle BEGIN response
established a probe, a read without a held transaction retained rows, and a
ROLLBACK completion certified an inventory.

After correcting the reader:

| Gate | Result |
| --- | --- |
| `cargo test --locked --offline -p ibcmd-dump --lib mssql_dump::postgres_infobase::tests -- --test-threads=1` | 15 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-rs --test integration native_export_commands::postgres_ --no-default-features -- --test-threads=1` | 7 passed, 0 failed |
| `cargo fmt --all --check` | pass |
| `tools/validate-physical-adapter-policy.ps1` | pass, unchanged baseline |
| `git diff --check` | pass |

The component suite includes positive ordinary/retained and stored-only reads,
rollback after read failure, and the three failing-first receipt cases. The
public query regression uses the clean-room File donor's existing stored
parts with the offline PostgreSQL wire fixture. It exercises six failed
completion controls (info, status and objects, explicit and implicit runtime
selection): the prior inventory and status file bytes remain identical, the
selected output stays absent, and the donor remains byte-identical. Only the
existing initial progress line is written, never a success or payload; the
single read session is not reused. The positive wire tests now return normal
transaction receipts rather than placeholder OK/Idle responses, and retain
their existing exact output and query-order assertions.

An initial component compile in a fresh worktree required the single 1,332-byte
tracked `Rights.xml` include from the pinned 1c-fixtures commit `0b42ad11`;
the Git blob `b32193a618153c10b5d339ee83bc74c19d52e5a6` was verified. No
full fixture checkout or new fixture was needed. The first public regression
run passed six tests and failed its stdout assertion: file-output errors
still have the documented initial progress line. The corrected test checks
the unchanged protocol and all seven passed. Each run's disposable temp root
was empty and removed immediately; the owned target was reused only for the
adjacent repeat/verification steps. No actual SQL database was created and
no platform executable was run. This is scoped offline evidence, not a new
native parity measurement or full local merge gate.

## Open acceptance boundary

The earlier frozen 107/108 native query comparison remains authoritative for
its sealed candidate. The implicit runtime of a truly empty 1529 database
cannot be inferred from its creation marker, and the synthetic Configuration
and Language selected-object names still lack direct independent native
query witnesses. No production selection or default runtime behavior is
changed here. Keep task `7-export-query-pg` open until its own exact native
comparison and remaining controls are satisfied; full CI and independent
review of the integrated increment remain separate.
