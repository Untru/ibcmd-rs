## ADDED Requirements

### Requirement: Safe additive fields on adopted objects

The extension update planner SHALL support an owned field added to an adopted catalog or document only when the complete transition is supported by an exact platform and storage witness, and SHALL preserve existing data, identities, indexes and unrelated extension state.

#### Scenario: Evidenced additive field with existing data

- **GIVEN** an adopted object with existing rows and a witnessed additive field transition
- **WHEN** the extension is staged and activated through ibcmd-rs
- **THEN** all original rows and reference identities remain usable, the new field has the witnessed default, and the resulting schema and metadata match the supported transition.

#### Scenario: New catalogue adoption with an owned enumeration reference

- **GIVEN** a witnessed catalogue adoption with borrowed members and a new owned enumeration in the same proposed update
- **WHEN** the planner verifies the active catalogue, its borrowed identities and the new enumeration
- **THEN** the plan adds the reciprocal borrowed mappings, allocates and seeds the enumeration in descriptor order, and relocates the catalogue with its original rows and its new reference field in the publication transaction.

#### Scenario: Unknown or conflicting transition

- **GIVEN** an ambiguous identity, unmeasured profile or dependency, unsupported field change, or unexpected physical schema
- **WHEN** an update is requested
- **THEN** it is refused before staging or publishing and the existing database remains unchanged.

#### Scenario: Failure or repeated application

- **GIVEN** an evidenced transition with existing data
- **WHEN** publication fails or the same update is applied again
- **THEN** a failure rolls back data and metadata together, and a repeat does not duplicate or alter existing records.
