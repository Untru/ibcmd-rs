## ADDED Requirements

### Requirement: Native-free local extension registry queries

`infobase config extension list` and `infobase config extension info --name`
SHALL read the active registry from the selected File, PostgreSQL or MSSQL
infobase without invoking a native executable or external SQL client. They
SHALL produce the independently measured native ordered field blocks and
stdout terminator. The empty inventory SHALL produce no bytes. An `info`
query SHALL require the exact stored name and produce only its block. The
source SHALL remain unchanged for success and failure.

#### Scenario: Existing and prepared extensions

- **GIVEN** a measured active registry with one or more extensions, including a prepared new or modified extension
- **WHEN** `list` or `info --name` is requested
- **THEN** the native active registry properties and digest are emitted, including zero active digest for a first staged extension
- **AND** prepared CAS content does not replace the active digest
- **AND** native field order, spelling, quoting and list order are preserved

#### Scenario: Missing or empty name

- **GIVEN** an absent extension or an invalid invocation
- **WHEN** `info --name` or `list` is parsed or executed
- **THEN** a missing name, unsupported option or absent exact extension name is refused with its measured command diagnostic and exit status
- **AND** no partial registry output is emitted

### Requirement: Bound and unfiltered registry snapshot

Registry census, physical-shape validation and payload reads SHALL belong to
one locked read-only view of the same selected database. A malformed value,
unclassified physical profile or invisible/incomplete registry SHALL fail
closed before output is written. An unsupported next-generation registry or
remote/session/authentication route SHALL not silently become a local active
query or an empty list.

#### Scenario: Registry drift or unsupported shape

- **GIVEN** a malformed registry envelope, row-level filtering, nonordinary or next-generation registry state, or a failed backend read
- **WHEN** a registry query is requested
- **THEN** it fails before any field block is emitted
- **AND** no source row, CAS record or database catalog is changed
