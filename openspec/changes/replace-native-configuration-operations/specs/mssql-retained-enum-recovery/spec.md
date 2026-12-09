## ADDED Requirements

### Requirement: Restore a committed SQL Server enumeration permutation

For a supported retained enumeration permutation, the SQL Server executor SHALL durably seal the typed preimage and the verified transaction postimage before committing. It SHALL record confirmation only after a verified commit on the same SQL Server session. The recovery command SHALL use the built-in SQL Server client and generate the reverse statements from the validated typed artifact.

#### Scenario: Restore the original stage and ordinal rows

- **GIVEN** an exclusive SQL Server publication of one retained enumeration permutation on a measured platform build, a matching confirmed recovery artifact, and the exact committed database postimage
- **WHEN** the caller recovers that permutation with `mssql-config-recover`
- **THEN** the tool SHALL restore the exact earlier ConfigSave stage, affected configuration and service rows and original ordinal rows in one verified transaction
- **AND** the database identity, relation and index identities, value identities and unrelated application data SHALL be preserved

#### Scenario: Refuse a recovery outside the sealed state

- **GIVEN** an incomplete or modified artifact, a database or relation mismatch, drift in the committed postimage, or a permutation that has already been recovered
- **WHEN** the caller requests recovery
- **THEN** the tool SHALL refuse before publishing any change

#### Scenario: Roll back an unsuccessful reverse transaction

- **GIVEN** a started reverse transaction with verified ownership
- **WHEN** cancellation, an error or a postcondition mismatch happens before commit
- **THEN** the tool SHALL roll back the held transaction and SHALL report an uncertain commit outcome separately from verified rollback
