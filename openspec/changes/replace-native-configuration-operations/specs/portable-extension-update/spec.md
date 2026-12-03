## ADDED Requirements

### Requirement: Strict active extension property transition

The implementation SHALL construct a native-compatible registry
property update for the measured local profiles, preserving all
unrequested properties, the active CAS root, metadata and opaque bytes.

#### Scenario: Measured flags and named profile

- **GIVEN** a valid active envelope, its retained physical rowversion and one or more explicit measured property changes
- **WHEN** the typed update is planned
- **THEN** only the requested property fields, the native prior-version stamp and backend-owned update clock/rowversion SHALL change
- **AND** UTF-8 ASCII or counted UTF-16LE profile encoding SHALL follow the measured wire representation.

#### Scenario: Corrupt or unclassified input

- **GIVEN** a malformed envelope, unclassified generation or unsupported scope
- **WHEN** the update is requested
- **THEN** it SHALL refuse before changing the infobase.

### Requirement: Atomic native-free local registry mutation

The `config extension update` command SHALL publish the whole verified
selected registry postimage atomically on the supported File, PostgreSQL
and MSSQL paths without platform processes.

#### Scenario: Settled infobase and exact selected extension

- **GIVEN** a settled local infobase, exact registry row/name and a bound native physical layout
- **WHEN** a measured update succeeds
- **THEN** the selected row and its native epoch transition SHALL read back exactly while all other rows, manifests and data remain unchanged.

#### Scenario: Pending state, concurrent drift or failed verification

- **GIVEN** a dirty or unclassified generation, duplicate registry identity, unavailable lock, changed preimage or invalid postimage
- **WHEN** the command attempts the update
- **THEN** it SHALL fail or roll back without publishing partial state, and SHALL not claim rollback if transaction completion is unknown.
