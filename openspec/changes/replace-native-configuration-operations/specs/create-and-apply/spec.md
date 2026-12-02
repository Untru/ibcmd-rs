## ADDED Requirements

### Requirement: Create and apply through the own backend executor

`infobase create --apply` SHALL apply the configuration staged by `--import`
or `--load` using the same own File/PostgreSQL/MSSQL executor as `config apply`.
It SHALL reuse the created target and storage profile, retain exclusivity and
recovery guards, and SHALL NOT launch a platform process or acknowledge a
backup on the operator's behalf.

#### Scenario: Initial source or CF followed by application

- **GIVEN** a disposable target and a supported XML/CF configuration
- **WHEN** create runs with import or load and apply, without platform tools
- **THEN** the active configuration and service/schema state are published
- **AND** the report contains both creation and application results
- **AND** a subsequent apply is a read-only no-op

#### Scenario: Application fails after creation

- **WHEN** creation and staging succeed but the own executor refuses or fails
- **THEN** the command fails and reports that the base has already been created
- **AND** it retains that base and the executor's recoverable source state
- **AND** it does not report successful application or erase the created base

#### Scenario: External SQL tool requested with combined application

- **WHEN** create is given both apply and sqlcmd
- **THEN** the command refuses before target creation
