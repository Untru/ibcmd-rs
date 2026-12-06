## ADDED Requirements

### Requirement: Combined creation uses the own executor of the actual storage

`infobase create --import/--load --apply` SHALL compose existing own creation,
staging and first publication for File, MSSQL and PostgreSQL. The combined
route SHALL bind the actual created storage target and supported target
profile, not infer a different database or physical profile from the source
XML dialect, and SHALL NOT execute the native platform tool. It SHALL retain
the existing own exclusive admission, verification and recovery contracts.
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
