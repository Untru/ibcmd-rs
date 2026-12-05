## ADDED Requirements

### Requirement: Native-free main configuration reset

`infobase config reset` SHALL discard only the complete ordinary main
configuration stage in ConfigSave on File, PostgreSQL and MSSQL. The own
executor SHALL hold the backend's write/transaction lock over the active
configuration and staged inventory, refuse unfinished or unclassified
inventory, and verify that ConfigSave is empty before publication. Active
Config, Files, Params, schema and application records SHALL remain unchanged.
A missing stage SHALL be a successful no-op. Failure before publication SHALL
leave the original state intact; an unobservable SQL COMMIT outcome SHALL
not be described as a confirmed rollback. Extension, server-session and
infobase-user-authenticated routes SHALL be explicitly refused until proven.

#### Scenario: Discard a later prepared configuration

- **GIVEN** an applied main configuration with a complete later stage
- **WHEN** config reset is run against its local backend
- **THEN** only the stage is discarded and the prior active configuration and records remain unchanged

#### Scenario: Discard the first stage

- **GIVEN** a created infobase with no active configuration and a complete first stage
- **WHEN** config reset is run
- **THEN** ConfigSave becomes empty and the empty active configuration and initial service state are retained

#### Scenario: No preparation to discard

- **GIVEN** a valid main configuration with an empty ConfigSave table
- **WHEN** config reset is run or repeated
- **THEN** the command succeeds without replacing rows or creating a file backup

#### Scenario: Invalid or unfinished state

- **GIVEN** unfinished-operation markers or an unproved staged inventory
- **WHEN** config reset is requested
- **THEN** it refuses before any durable stage deletion or source change
