## ADDED Requirements

### Requirement: Validate command references before publication
The validator SHALL check stored command group and picture UUIDs against the
completed index or the corresponding system vocabulary without mutating IR.

#### Scenario: Forward reference
- **GIVEN** a command preceding a user group and a system picture
- **WHEN** validation runs after indexing
- **THEN** both references pass and the command retains its stored identifiers

#### Scenario: Invalid batch
- **GIVEN** missing and wrong-kind targets across commands
- **WHEN** validation runs with any worker count
- **THEN** it returns all errors ordered by source row and field with owner, target and expected kind
- **AND** the caller SHALL publish nothing and the original values remain encodable
