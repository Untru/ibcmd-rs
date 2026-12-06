## ADDED Requirements

### Requirement: Supported engine and transport admission
Direct MSSQL XML import SHALL require SQL Server 2019 (15.x) or newer and retain
the caller's encrypted transport and certificate policy without automatic downgrade.
The supported transport SHALL be the built-in TDS client. An external sqlcmd/bcp
backend SHALL refuse locally before starting a process or issuing a database request.

#### Scenario: External tools cannot establish the import transport contract
- **GIVEN** an external sqlcmd/bcp backend, with either certificate-trust setting
- **WHEN** standard direct import is prepared
- **THEN** it refuses with a diagnostic requiring the built-in encrypted TDS client
- **AND** no executable is started and no network, target or temporary write occurs

#### Scenario: Older or unknown server
- **GIVEN** an engine older than 15.x or unavailable version facts
- **WHEN** import admission is evaluated
- **THEN** it refuses with the supported minimum before target or temporary writes

#### Scenario: Initial result handling
- **GIVEN** an admitted engine and a requested certificate policy
- **WHEN** the initial target state is read
- **THEN** results are serialized on the client without FOR JSON
- **AND** preparation uses the same policy and never silently trusts a certificate

### Requirement: Prepared-state integrity and atomic replacement
Direct import SHALL verify the complete source tree and publish only the exact
prepared bytes against the unchanged target state in one guarded transaction.

#### Scenario: Concurrent target change
- **GIVEN** a captured preparation state
- **WHEN** any relevant Config, ConfigSave or dynamic Params row changes
- **THEN** publication refuses under locks before replacing ConfigSave

#### Scenario: Large or altered staged payload
- **GIVEN** complete prepared parts including BinaryData longer than 8000 bytes
- **WHEN** a loaded part is missing, duplicated, added or changed at any offset
- **THEN** complete SHA-256 and identity checks refuse before target publication

#### Scenario: Source mismatch or transaction failure
- **GIVEN** a source-tree mismatch or an error before COMMIT
- **WHEN** import runs
- **THEN** Config and the prior ConfigSave remain unchanged

### Requirement: Native acceptance provenance
SQL 2019 acceptance SHALL record exact source/binary/SQL/native versions, complete
comparisons and separate preparation/import, native apply and full-cycle timings.

#### Scenario: Native apply uses its own exact platform
- **GIVEN** a successfully imported disposable SQL 2019 database
- **WHEN** native apply and export are measured
- **THEN** their exact native build and hashes are retained
- **AND** no different OWN apply profile is substituted
