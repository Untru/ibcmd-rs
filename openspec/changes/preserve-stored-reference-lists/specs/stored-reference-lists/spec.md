## ADDED Requirements

### Requirement: Preserve and resolve list identities

The exporter SHALL retain ordered identities and wrapper semantics for Subsystem,
CommonAttribute, FunctionalOption and FunctionalOptionsParameter.

#### Scenario: Rename a target

- **GIVEN** a stored list with a target indexed later
- **WHEN** the target is renamed without changing its identity
- **THEN** projections use the new name and re-encoding preserves stored identities and order

#### Scenario: Invalid member

- **GIVEN** a selected descriptor with a malformed list, missing target or incompatible target kind
- **WHEN** publication is validated
- **THEN** the exporter rejects the selection before writing its descriptors
