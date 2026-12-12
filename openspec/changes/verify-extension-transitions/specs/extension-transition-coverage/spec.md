## ADDED Requirements

### Requirement: Check versioned extension pairs
The offline gate SHALL exercise both XML editions with stable identities, explicit versions and separate physical evidence.

#### Scenario: A generated update loses a service or type
- **GIVEN** source inputs for the initial image and update
- **WHEN** a required body, type or permission is lost
- **THEN** the check fails before publication.

#### Scenario: A physical layout is unknown
- **GIVEN** an unmeasured indexed dimension
- **WHEN** the extension schema is planned
- **THEN** the check requires an explicit refusal before writes and reports the missing evidence separately.

### Requirement: Track model observations
The gate SHALL distinguish observed XML examples from tested conversions and measured SQL publication.

#### Scenario: Coverage shrinks
- **GIVEN** a pinned set of observed features
- **WHEN** a covered case disappears or the model inventory changes
- **THEN** CI requires review and identifies the changed coverage.
