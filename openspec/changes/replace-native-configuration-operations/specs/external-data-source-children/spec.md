## ADDED Requirements

### Requirement: Native-independent external data source child descriptors

The configuration source compiler SHALL compile the supported Designer XML
ExternalDataSource child graph into native-compatible descriptor rows and
generated identities without accessing the external data source itself or
launching a platform executable. The graph SHALL retain file-owned tables,
cubes and dimension tables, inline fields, dimensions, resources and functions,
their semantic properties, ordering, identities and resolved references.

#### Scenario: A complete nested external data source is imported

- **GIVEN** a valid clean-room XML source tree with nested ExternalDataSource
  metadata on an evidenced 8.3.27 or 8.5.1 profile
- **WHEN** the candidate compiles the source and applies it to a disposable
  File, PostgreSQL or MSSQL infobase
- **THEN** all native-compatible descriptor identities and collection members
  are present, the native oracle's source export and represented service state
  agree, and repeated application does not change the published state

#### Scenario: The source graph is incomplete or corrupted

- **GIVEN** a missing sidecar, duplicate identity, unresolved required field
  reference, or unsupported physical property/layout
- **WHEN** the candidate validates or compiles the source
- **THEN** it refuses before database mutation and identifies the unrepresented
  input; it does not omit fields, substitute unrelated identities, or create an
  empty child collection for a nonempty source
