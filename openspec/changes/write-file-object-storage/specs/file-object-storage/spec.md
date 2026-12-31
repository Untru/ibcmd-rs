## ADDED Requirements

### Requirement: Prepare a file object generation

A write session SHALL build a prepared generation from complete logical rows
and publish all its storage changes together.

#### Scenario: Prepare new content

- **GIVEN** active 8.5.4 object storage and resolved main and database references
- **WHEN** a complete supported main configuration is staged
- **THEN** missing framed objects and a kind 1 generation are appended
- **AND** the commit parent is the previous main tree ID
- **AND** main:head moves to the commit while CONFIG and the database reference stay unchanged.

#### Scenario: Classic storage is active

- **GIVEN** CONFIG.version selects classic storage, even if both object references survive
- **WHEN** an object write is requested
- **THEN** the writer refuses before consuming the stream and leaves the database and backup unchanged.

#### Scenario: Retained preparation after conversion or reset

- **GIVEN** active object storage with older CONFIGSAVE rows
- **WHEN** a supported configuration is prepared
- **THEN** the writer retains every old row and appends only the missing version marker
- **AND** a matching existing marker retains its timestamps.

#### Scenario: Load versions

- **GIVEN** a CF load with a complete versions inventory and matching UUIDs where supplied
- **WHEN** the configuration tree is built
- **THEN** version entries contain little-endian UUIDs followed by four zero bytes
- **AND** an ordinary import omits the versions tree.

#### Scenario: Incomplete import or CF load

- **GIVEN** either source without a versions inventory or with an inventory that disagrees with the files
- **WHEN** the writer receives the rows
- **THEN** it refuses publication even if all supplied files have UUIDs.

#### Scenario: Conflicting marker or unmeasured mode combination

- **GIVEN** an incompatible CONFIGSAVE.version or an unmeasured combination of source, incoming mode and applied mode
- **WHEN** a write is requested
- **THEN** the writer refuses before copying the database and gives recovery instructions.

#### Scenario: Large inline value

- **GIVEN** a complete configuration with a value larger than the measured samples
- **WHEN** the value fits the native fields, shared payload limit and session budgets
- **THEN** sample size alone SHALL NOT prevent writing or reusing the object.

#### Scenario: Repeat or restore

- **GIVEN** a stored kind 1 generation with the requested root tree
- **WHEN** that configuration is prepared again
- **THEN** its existing commit is reused without appending duplicate objects or generations.

#### Scenario: Unsupported input or interrupted publication

- **GIVEN** either reference missing, block storage, an oversized value, an unmeasured mode or marker combination, unsupported features or incomplete rows
- **WHEN** a write is requested
- **THEN** the operation refuses and preserves the database and backup
- **AND** a failure while staging also leaves both unchanged.
