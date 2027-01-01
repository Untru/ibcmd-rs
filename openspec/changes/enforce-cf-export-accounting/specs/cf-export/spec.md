## ADDED Requirements

### Requirement: Account for stored rows before publication

The default CF export SHALL refuse unclassified omissions on every profile
and report the row id, kind and name, marking unavailable facts as unknown.

#### Scenario: Unknown descriptor or companion

- **GIVEN** a row with no source output and no known native omission
- **WHEN** the user exports without extra flags
- **THEN** the command exits nonzero and identifies the row
- **AND** it publishes no index and replaces no existing tree

#### Scenario: Known absence

- **GIVEN** a service record or a body decoded to a known empty native result
- **WHEN** no individual file is produced
- **THEN** the report counts the absence and identifies its kind

### Requirement: Require the snapshot inventory

An ordinary configuration snapshot export SHALL produce ConfigDumpInfo.xml.

#### Scenario: Missing or unroutable versions

- **GIVEN** a snapshot with a missing versions row or an unresolved inventory route
- **WHEN** the inventory cannot be written
- **THEN** export identifies the missing inventory and exits nonzero
- **AND** it publishes no index and replaces no existing tree
