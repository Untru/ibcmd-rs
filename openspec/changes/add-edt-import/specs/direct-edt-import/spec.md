## ADDED Requirements

### Requirement: Direct EDT project import across all supported infobase backends
The system SHALL allow `infobase config import` and `infobase create --import`
to import a complete EDT project (`DT-INF`, `src`) into File (`.1CD`),
Microsoft SQL Server, and PostgreSQL infobases when `--source-format edt` and an
explicit `--source-profile` are supplied, without leaving an intermediate XML
tree in the user workspace.

#### Scenario: Provenance-stripped typed EDT import into File, MSSQLServer, or PostgreSQL
- **WHEN** a valid EDT project (with or without `.ibcmd-provenance`) is passed
  to `infobase config import --source-format edt --source-profile <profile>` or
  `infobase create --import <dir> --source-format edt --source-profile <profile>`
- **THEN** the configuration is validated, converted in an ephemeral private
  stage, verified against the compiled `ConfigSave` rows, and staged into the
  target infobase, and the ephemeral stage is removed on completion.

#### Scenario: Missing or mismatched EDT CLI coordinates
- **WHEN** `--source-format edt` is given without `--source-profile`, or
  `--source-profile` is given without `--source-format edt`, or an unknown
  `--source-format` value is passed
- **THEN** argument parsing refuses the invocation with exit code 2 before
  reading files or connecting to any database.

### Requirement: Fail-closed preflight before database mutation
The system SHALL validate the EDT profile and complete EDT project before
opening, locking, backing up, or creating any target infobase.

#### Scenario: Invalid or incomplete EDT project leaves database untouched
- **WHEN** the EDT project contains a malformed descriptor, unknown file,
  unknown profile, or unconvertible construct
- **THEN** the command fails with the offending file path in stderr, writes
  nothing to `ConfigSave`, creates no backup file or database, and leaves an
  existing `.1CD` file byte-for-byte unchanged.
