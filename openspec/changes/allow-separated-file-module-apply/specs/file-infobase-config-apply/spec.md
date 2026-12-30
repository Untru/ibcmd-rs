## ADDED Requirements

### Requirement: Existing common module apply with separated empty extension registries

File configuration apply SHALL accept an otherwise supported single common module change when the four empty extension registries match the measured restored layout with one Boolean use flag and one nullable numeric separator of precision seven and scale zero.

#### Scenario: Applying a staged module

- **GIVEN** an existing File configuration with the matching published schema and physical registries and no pending extension state
- **WHEN** a single common module body changes and the existing publication checks pass
- **THEN** apply publishes the module and clears the stage while preserving the schema and registries

#### Scenario: Unproven registry state

- **GIVEN** a mismatch in schema, fields, indexes or separator identities, a nonempty registry or an unsupported transition
- **WHEN** the separated registry path is evaluated
- **THEN** apply refuses without changing the database or its previous backup
