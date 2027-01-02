## ADDED Requirements

### Requirement: Retained Catalog attribute type edits

Full File configuration import SHALL stage supported edits to the type of an existing direct Catalog attribute without losing other attributes or modifying the active schema.

#### Scenario: Variable string length, Boolean or Number

- **GIVEN** a retained Catalog with a variable string attribute of length 20
- **WHEN** the edited XML changes the length to 50 or changes the type to Boolean or Number with the corresponding fill value
- **THEN** the staged export reflects the edit and preserves sibling attributes

#### Scenario: Unrepresentable edit

- **GIVEN** a Catalog edit that cannot be represented faithfully
- **WHEN** import cannot verify its full round trip
- **THEN** it refuses without writing the database or previous backup
