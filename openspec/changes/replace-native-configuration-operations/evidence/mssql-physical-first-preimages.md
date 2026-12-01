# First-publication physical preimages — #817

Two real SQL Server regressions were observed on the initial executor:

- A saved plan still published after `ALTER TABLE Config ADD ... NULL`.
  Row preimages alone did not bind the storage definitions.
- A complete main stage published while ConfigCASSave held an unresolved
  extension payload. The initial environment check omitted extension staging.

The first executor now captures physical catalog definitions and the
verified IBVersion identity. Its transaction binds columns, indexes,
constraints and triggers for the storage tables, with their physical IDs,
under the same storage locks. It rechecks the shared evidenced column
contract inside the transaction, including Files for row replacement.
The original five-table profile fingerprint remains unchanged.

Planning and locked execution both require empty CAS/CASSave and all four
extension registries for this initial path. A pending extension is not
silently treated as an initialized main configuration. Recovery checks the
same physical storage proof before restoring preimages.

The new physical module has an empty policy inventory. All earlier
baseline occurrences are preserved. No external package, application-name
rule, SQL translation or platform process was introduced.

Local checks passed: 159 mssql-live tests (one opt-in test ignored), two
first-executor tests and all-target clippy for both owning crates. Direct
SQL Server execution validated the catalog observation and six-table shape
guard; adding a Files column was refused. The clean integrated source `5baf7f50e20d5ec465f3a11dd20da106943aa445`
was built with `cargo build --locked --profile iter --no-default-features
--bin ibcmd-rs`; source identity and clean status were checked before and
after the build. The executable SHA-256 is
`b237b56ddb6bd411072aa363d5752c6f00c2ab1166856cb0ec689393c117ec8d`.
Its version output alone does not carry a commit; the separate build receipt
binds the source and executable.

The original saved-plan/ALTER regression now refuses the stale layout and
preserves the complete changed database snapshot (`mssql-first-layout-06544c06`).
The original ConfigCASSave-orphan regression now refuses main publication
and preserves its complete source (`mssql-first-pending-f4320199`). Both
were previously red on the earlier executor. Every candidate command used
an empty PATH and removed platform-discovery environment variables.

The same executable also completed four fresh first-publication cycles:
both platform profiles, each with the public minimal input and with the
clean generated two-catalog/document input. All staged/active export files
matched, repeats preserved complete snapshots, and recovery restored the
exact complete source across all 72/75 tables
(`mssql-first-owned-36521fc9`). A separate two-profile run reconfirmed
unchanged dry-run/rehearsal, rollback after a late injected error, stale
row-header refusal, unrelated control-table preservation, refusal to discard
new application records on recovery, and exact recovery after removing only
the injected record (`mssql-first-negative-79d4d01b`). All disposable SQL
databases were dropped after their measurements.

These receipts prove the measured initial classes and guards. Existing
configuration changes, all metadata families, data migration, and complete
backend independence remain open acceptance work for #817. Fresh independent
review and final integrated CI are still required.
