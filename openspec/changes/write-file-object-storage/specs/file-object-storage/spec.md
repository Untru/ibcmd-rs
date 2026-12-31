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
- **AND** a valid existing marker retains its mode and timestamps even when the incoming mode differs.

#### Scenario: Load versions

- **GIVEN** a CF load with a complete versions inventory and matching UUIDs where supplied
- **WHEN** the configuration tree is built
- **THEN** version entries contain little-endian UUIDs followed by four zero bytes
- **AND** an ordinary import omits the versions tree.

#### Scenario: Incomplete import or CF load

- **GIVEN** either source without a versions inventory or with an inventory that disagrees with the files
- **WHEN** the writer receives the rows
- **THEN** it refuses publication even if all supplied files have UUIDs.

#### Scenario: Unsupported marker or mode combination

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

### Requirement: Route complete file configuration commands

Commands SHALL select the active store under the write lock and bind
publication to the physical snapshot used for planning.

#### Scenario: Replace the main configuration

- **GIVEN** a new, prepared or applied object store
- **WHEN** full XML import or CF load has a measured marker combination
- **THEN** the command prepares a generation over main:head and reports the backup and physical CONFIGSAVE counts.

#### Scenario: File changed after planning

- **GIVEN** the file no longer matches the source snapshot
- **WHEN** publication is requested
- **THEN** the command refuses without replacing either file.

#### Scenario: First apply in a measured classic mode

- **GIVEN** an empty database generation and an applicable preparation below mode 80503
- **WHEN** the ordinary first publication plan for 8.5.4 passes
- **THEN** a single publication restructures the database, writes CONFIG, clears CONFIGSAVE and removes db:head while retaining main:head.

#### Scenario: Repeated XML imports before apply

- **GIVEN** an object store prepared in mode 80324
- **WHEN** XML in mode 80504 replaces the preparation
- **THEN** CONFIGSAVE.version retains 80324 and main:head carries 80504.

#### Scenario: Repeated imports in classic storage

- **GIVEN** classic storage with an active configuration in mode 80324
- **WHEN** full imports prepare mode 80504 and then 80324 before apply
- **THEN** CONFIGSAVE.version changes from format 217 with the object feature to format 216 with no features
- **AND** neither preparation changes CONFIG.version.

#### Scenario: No existing marker on CF load

- **GIVEN** object storage without CONFIGSAVE.version
- **WHEN** an initial CF in mode 80327 is loaded into the empty store
- **THEN** the marker uses mode 80504 and the configuration blob uses 80327
- **AND** unmeasured initial CF marker combinations are refused before publication.

#### Scenario: Apply requires object schema publication

- **GIVEN** a preparation requiring an unmeasured transition
- **WHEN** import succeeds and apply is requested
- **THEN** import advises using native apply and apply refuses without changing the file.

#### Scenario: Reset a preparation

- **GIVEN** a prepared main generation and a resolved database generation
- **WHEN** reset succeeds
- **THEN** main:head points to the database commit and history and CONFIGSAVE remain unchanged.
