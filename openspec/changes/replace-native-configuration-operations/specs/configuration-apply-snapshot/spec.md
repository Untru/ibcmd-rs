## ADDED Requirements

### Requirement: Explicit initial configuration state

The shared apply snapshot SHALL distinguish an empty active configuration
from an applied configuration. Missing or malformed `versions` in a
nonempty active configuration SHALL be rejected; the planner SHALL NOT
invent an active generation. First application SHALL require complete
staged root, version and versions rows and the corresponding descriptor.
Recognizing this state alone SHALL NOT authorize publishing an apply
without its schema and service bootstrap.

#### Scenario: Own-created base has no active generation

- **WHEN** Config is empty and ConfigSave contains a complete first stage
- **THEN** the snapshot identifies first application without an old generation
- **AND** the executor must bootstrap schema and service state before publication

#### Scenario: Existing configuration loses its versions row

- **WHEN** Config has other rows but no complete versions row
- **THEN** snapshot validation fails before any mutation

### Requirement: Bind every physical input

The snapshot SHALL preserve and fingerprint every physical row's name,
part number, timestamps, attributes, declared size and bytes. Timestamp
representations SHALL be tagged by backend. Duplicate row keys,
inconsistent or incomplete part sets, reused active generations and
unfinished schema generations SHALL be rejected before publication.

#### Scenario: A header changes without a content change

- **WHEN** a source row's timestamp, attributes, size or part changes
- **THEN** its snapshot identity changes even if its binary content is identical

#### Scenario: Interrupted restructuring remains pending

- **WHEN** SchemaStorage is not idle or differs from the published main schema
- **THEN** first-application classification does not admit the unfinished state

### Requirement: File preimages retain their publication descriptor

The File snapshot reader SHALL use the same descriptor and write lock for
configuration rows, service records and physical table descriptions. It SHALL
reject unclassified service descriptor layouts, select schema fields by
validated names and native types, preserve File
timestamp bytes and return a complete file/filesystem identity. Snapshot-bound
publication SHALL recheck that identity before work and after the final caller
check, without reopening the source or weakening existing recovery, identity
or permission gates.

Before reading a snapshot, the writer SHALL compare the locale and complete
parsed table descriptions with its cached session metadata.

#### Scenario: A File schema description changes field order

- **WHEN** supported service columns are described in a different order
- **THEN** the snapshot reads their values by name and validated native types
- **AND** duplicate columns or values of an incompatible type are rejected

#### Scenario: The physical source changes at the final check

- **GIVEN** a completed private generation and an earlier File source identity
- **WHEN** the held source descriptor no longer hashes to that identity
- **THEN** publication is refused and the previous backup remains untouched
- **AND** no partial private generation is published

#### Scenario: The returned semantic preimage is edited in memory

- **GIVEN** a File snapshot whose held physical source is unchanged
- **WHEN** a caller changes its returned configuration preimage
- **THEN** checking that snapshot against the held session refuses it
- **AND** no recovery or raw-state admission is implied
