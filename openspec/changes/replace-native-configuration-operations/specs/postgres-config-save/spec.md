## ADDED Requirements

### Requirement: PostgreSQL saves configuration through the existing CF writer

The PostgreSQL `infobase config save` route SHALL use one coherent read-only
database snapshot and the existing stored-row publication and CF writer.
All selected physical inputs SHALL be locked for reading before the first
snapshot SELECT. `--db` SHALL neither read nor lock ConfigSave.
The reader SHALL admit ordinary unfiltered tables, hold the same transaction
identity and verify command receipts, row counts and final COMMIT before any
output is published.
Without `--db` it SHALL save the completed staged main configuration over
active rows, following the existing File/MSSQL contract. With `--db` it SHALL
save active configuration alone. No native tool or SQL command-line client
SHALL execute the candidate operation.

#### Scenario: Main and database configurations differ

- **GIVEN** active configuration and a complete differing stage
- **WHEN** save runs with and without `--db`
- **THEN** each CF SHALL contain the corresponding published row bytes
- **AND** loading and exporting it SHALL preserve the complete source tree.

#### Scenario: The stage is incomplete or exclusively locked

- **GIVEN** a valid active configuration
- **WHEN** an incomplete stage is present
- **THEN** default save SHALL use the active configuration as the shared contract specifies
- **WHEN** `--db` is used while ConfigSave is exclusively locked
- **THEN** save SHALL complete from Config alone without waiting for ConfigSave.

#### Scenario: Saving fails

- **GIVEN** an existing output file
- **WHEN** source reads, validation or CF publication fails
- **THEN** the prior output and database SHALL remain unchanged
- **AND** stored unfinished-operation markers SHALL not be hidden by a stage.

### Requirement: Normal configuration save accounts for owned source data

Normal File, PostgreSQL and MSSQL `infobase config save` SHALL use the
explicit Source operation policy for the complete owned row set. Valid source
data SHALL NOT be rejected merely for compression ratio or a synthetic heap
budget. Checked allocation, cancellation, native format bounds, complete
payload validation, exact reopen and atomic no-clobber publication SHALL
remain in force. The bounded research API SHALL retain its bounded policy.

#### Scenario: Repetitive valid source text

- **GIVEN** a valid configuration row whose decoded text exceeds the bounded
  compatibility compression ratio
- **WHEN** normal configuration save writes CF
- **THEN** the complete checked artifact SHALL preserve its original packed bytes
- **AND** bounded callers SHALL still enforce their explicit resource policy.
