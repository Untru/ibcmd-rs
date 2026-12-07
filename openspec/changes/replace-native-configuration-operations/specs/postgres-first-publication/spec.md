## ADDED Requirements

### Requirement: PostgreSQL executes the shared first-publication plan

An uninitialized PostgreSQL infobase SHALL apply an admitted complete staged
configuration through the shared portable planner, typed PostgreSQL DDL and
one owned publishing transaction. It SHALL preserve untouched physical rows,
publish configuration, services and schema together, and verify every planned
output before confirming COMMIT, without native ibcmd or a command-line SQL
client. Structural plans SHALL rebind their source after obtaining persistent
catalog locks before the publishing snapshot. Unrepresented structure,
unsupported DDL behavior, and unavailable existing server permissions SHALL be
refused before publication. An empty, validated stage SHALL be a checked no-op.
Nonempty staged publication SHALL require a named supported target platform
(`--platform`, explicit `platform-version`, a database binding or explicit
environment/settings platform, or the actual create result).
Source XML dialect and configuration compatibility SHALL NOT select the physical
target profile. An unnamed empty, validated stage MAY complete as a no-op.

#### Scenario: First apply and repeat without the platform

- **GIVEN** an own-created PostgreSQL infobase with a complete admitted first stage
- **WHEN** own config apply runs with no native executable
- **THEN** ConfigSave SHALL become empty and shared-plan outputs SHALL match
- **AND** created tables SHALL match the admitted typed structure
- **AND** a repeat with no new stage SHALL publish nothing.

#### Scenario: An operation or postcondition fails

- **GIVEN** a publication transaction with complete physical preconditions
- **WHEN** DDL, row writing or final verification fails before COMMIT
- **THEN** all publication changes SHALL roll back.
- **WHEN** a COMMIT receipt is missing or unexpected
- **THEN** the executor SHALL NOT report successful publication.

### Requirement: First publication retains exact modified preimages

Before the first persistent mutation the executor SHALL capture the modified
configuration/service-row preimages, schema and plan fingerprints in a unique
complete artifact. Untouched physical rows SHALL NOT be rewritten or copied
into the artifact. Rehearsal SHALL execute verification and confirm rollback.
The artifact SHALL remain when COMMIT may have been attempted; it is not yet
an automatic recovery command or a complete database backup.

#### Scenario: Rehearsal

- **GIVEN** a valid admitted first-publication plan
- **WHEN** it is rehearsed
- **THEN** the executor SHALL confirm rollback and remove its unused preimages.

### Requirement: PostgreSQL create can stage and first-apply an admitted configuration

When explicitly selected through `--dbms=PostgreSQL`, create with `--import` or
`--load` and `--apply` SHALL invoke first apply after successful creation and
staging, using the actual created platform profile. Failure of that last phase
SHALL NOT be reported as a successful create-with-apply operation.

#### Scenario: Creation and first publication

- **GIVEN** an admitted first-publication input and valid create arguments
- **WHEN** PostgreSQL create stages it with `--apply`
- **THEN** the command SHALL report success only after confirmed own apply.
