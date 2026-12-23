## ADDED Requirements

### Requirement: Reproducible property observations

The pilot SHALL identify build, input digest, operation, object identity, field
and prior state and distinguish measured results from independent expectations.

#### Scenario: Omission

- **GIVEN** a previous value and an edited tree missing one tag
- **WHEN** an update succeeds
- **THEN** record tag presence and value after export
- **AND** report missing independent evidence explicitly

#### Scenario: Wrong reference

- **GIVEN** an independent expected field value
- **WHEN** the observed value differs
- **THEN** the comparison fails

### Requirement: Refusal safety

The pilot SHALL detect publication on refusal.

#### Scenario: Existing configuration

- **GIVEN** an existing file infobase or base CF
- **WHEN** the command rejects the edit
- **THEN** the existing exported configuration or base CF is unchanged
- **AND** no new output CF exists
