## ADDED Requirements

### Requirement: Combined creation uses the own executor of the actual storage

`infobase create --import/--load --apply` SHALL compose existing own creation,
staging and first publication for File, MSSQL and PostgreSQL. The combined
route SHALL bind the actual created storage target and supported target
profile, not infer a different database or physical profile from the source
XML dialect, and SHALL NOT execute the native platform tool. It SHALL retain
the existing own exclusive admission, verification and recovery contracts.
It SHALL bind the exact prepared staging parts from the creation/staging
writer to the held publication preimage, without substituting a later
unbound read of ConfigSave. A source-bearing creation SHALL NOT report
success for a missing or replaced stage or a no-op application.
Unsupported managed/remote or external SQL-tool options SHALL refuse before
creation. A failed apply SHALL NOT erase the created base or its preparation.

#### Scenario: SQL first publication follows creation

- **GIVEN** an admitted configuration and supported target profile
- **WHEN** create with `--import` or `--load` and `--apply` succeeds
- **THEN** the own executor SHALL apply the exact created SQL target
- **AND** the report SHALL identify both the creation and confirmed apply.

#### Scenario: Apply refuses after creation

- **GIVEN** a successful creation and staged configuration
- **WHEN** the own apply refuses or cannot confirm its result
- **THEN** the combined command SHALL NOT report successful apply
- **AND** the report SHALL retain the actual created target and separate
  apply refusal; the created and staged state SHALL remain owned by the user.

#### Scenario: The prepared stage changes before first publication

- **GIVEN** successful creation with a prepared source configuration
- **WHEN** that stage is cleared or its physical prepared content is replaced
  before the own executor acquires the publication preimage
- **THEN** the combined route SHALL refuse before writing anything in apply,
  even if the replacement claims the original generation UUID
- **AND** an intentionally blank File creation without a source may still
  confirm its unchanged empty state as a no-op.
