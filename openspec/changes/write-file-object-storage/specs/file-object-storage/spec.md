## ADDED Requirements

### Requirement: Prepare a file object generation

A write session SHALL build a prepared generation from complete logical rows
and publish all its storage changes together.

#### Scenario: Prepare new content

- **GIVEN** supported 8.5.4 object tables and a resolved main reference
- **WHEN** a complete supported main configuration is staged
- **THEN** missing framed objects and a kind 1 generation are appended
- **AND** the commit parent is the previous main tree ID
- **AND** main:head and CONFIGSAVE.version are updated while CONFIG and the database reference stay unchanged.

#### Scenario: Load versions

- **GIVEN** a CF load with a UUID for each object and external file
- **WHEN** the configuration tree is built
- **THEN** version entries contain little-endian UUIDs followed by four zero bytes
- **AND** an ordinary import omits the versions tree.

#### Scenario: Repeat or restore

- **GIVEN** a stored kind 1 generation with the requested root tree
- **WHEN** that configuration is prepared again
- **THEN** its existing commit is reused without appending duplicate objects or generations.

#### Scenario: Unsupported input or interrupted publication

- **GIVEN** a missing main reference, block storage, oversized value, unmeasured mode, storage-marked input or incomplete rows
- **WHEN** a write is requested
- **THEN** the operation refuses and preserves the database and backup
- **AND** a failure while staging also leaves both unchanged.
