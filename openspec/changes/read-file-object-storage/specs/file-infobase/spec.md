## ADDED Requirements

### Requirement: Read the authoritative file configuration
The reader SHALL resolve the selected object store without overlaying either classic table.

#### Scenario: A newer preparation covers an applied configuration
- **GIVEN** distinct config subtrees under main:head and db:head
- **WHEN** the caller reads the main configuration, the database configuration and the pending state
- **THEN** the main configuration comes from main:head and the database configuration comes from db:head
- **AND** the preparation is pending and the generation ID equals the main config subtree OID

#### Scenario: A migrated base has obsolete classic rows
- **GIVEN** an object-backed base with different commits sharing a config subtree and stale classic rows
- **WHEN** the caller exports or inspects the configuration
- **THEN** only that subtree supplies configuration rows and no preparation is pending

#### Scenario: Switching modes within object storage
- **GIVEN** CONFIG.version still carries 80503 after native apply in mode 80504 or the reverse
- **WHEN** the database configuration is read
- **THEN** db:head supplies the actual applied mode in both directions

### Requirement: Reject invalid or unsupported storage
The reader SHALL validate object identity, type, sizes, stream completion and tree membership before returning rows.

#### Scenario: An object cannot be verified
- **GIVEN** a missing object, invalid frame, unsupported block, null payload or invalid generation
- **WHEN** the caller exports a configuration
- **THEN** reading fails with context and no configuration files are published

#### Scenario: An object-backed configuration is populated
- **GIVEN** a populated object store
- **WHEN** a classic-only mutation of the main configuration is requested
- **THEN** the write guard refuses before the database is changed
