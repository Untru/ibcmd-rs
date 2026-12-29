## ADDED Requirements

### Requirement: Additive File register update

The named File extension import and apply SHALL preserve old records when
appending one Boolean resource to a supported owned information register.

#### Scenario: Existing rows

- **GIVEN** File 8.3.27.2214 without data separation and an active extension with a populated independent nonperiodic register
- **WHEN** the XML adds a Boolean resource and updates the version and the operator imports and applies it
- **THEN** the active version, field identities, schema and records agree after reopening
- **AND** the old rows retain their keys and values with the added resource false
- **AND** the added resource can be written and read as true

#### Scenario: Incompatible edit

- **GIVEN** the same populated register
- **WHEN** a prior field type is changed
- **THEN** import refuses before writing any stage, metadata or records

#### Scenario: Mismatched physical state

- **GIVEN** a prepared register update
- **WHEN** the held physical table differs from the supported preimage
- **THEN** apply refuses without publishing any changes to data, registry or stage
