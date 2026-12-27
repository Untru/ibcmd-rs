## ADDED Requirements

### Requirement: Owner-relative field identity
The exporter SHALL preserve ordered UUID and marker segments and validate their ownership before projecting fields.

#### Scenario: Late field
- **GIVEN** two owners with a field of the same name
- **WHEN** the local field is indexed after its consumer
- **THEN** the stored UUID resolves to the local field

#### Scenario: Wrong field or section
- **GIVEN** a missing or foreign local field, a contradictory section path or a field bound to the wrong characteristic source
- **WHEN** the completed index is used
- **THEN** the invalid descriptor is rejected before writing its XML

#### Scenario: External path
- **GIVEN** an external data path in raw UUID form
- **WHEN** it is projected
- **THEN** its ordered external segments retain their raw spelling
