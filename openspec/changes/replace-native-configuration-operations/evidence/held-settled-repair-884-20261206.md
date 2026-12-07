# Held settled SQL repair admission

Regression commit `0931ddf39` was red on both separate tests:

- MSSQL: the ordinary settled repair called the pooled physical reader
  before the table identities and visibility were admitted.
- PostgreSQL: a nonordinary public relation reached LOCK before refusing.

The integrated `b9d518fe8` fixes both. The exact tests passed (MSSQL
settled repair 1/1; PostgreSQL snapshot protocol 23/23, including a
changed OID that is refused before reading any configuration payload).
Scoped `cargo clippy --locked --offline -p ibcmd-config-apply --lib -- -D warnings`
passed. The execution observes an ordinary catalog before table locks,
rechecks identities under the held transaction, and confirms the complete
physical read and transaction completion without persistent SQL writes.

These are synthetic protocol checks, not live SQL acceptance. SQL repair
still supports only the genuinely settled no-op. Interrupted SQL,
populated File generations and later repair phases remain open.

The integrated `4cf539115` also passed the File initial repair and
existing-module counted-prefix tests. The isolated RED/GREEN cycle's
2,615,921,478-byte target, temporary fixture copies and worktree were
removed and their absence checked. The empty temporary directory was
retained because the filesystem returned an error on removal; no
diagnostic database or export was retained.
