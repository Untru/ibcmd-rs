# First-publication physical preimages — #817

Historical observations, retained for the physical-precondition rationale.
#872 does not emit executable post-commit restore SQL; this historical
recovery path is superseded by selective preimage evidence and explicit backup.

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
guard; adding a Files column was refused. The end-to-end saved-plan and
pending-extension regressions must also pass with the rebuilt integrated
candidate before this refinement is accepted as complete.
