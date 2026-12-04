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

### Requirement: Canonical source inventory binds external-source descriptor ownership

The source-to-EDT canonical inventory SHALL preserve separately stored
ExternalDataSource Table/Cube and Cube DimensionTable objects as metadata
with the exact owner UUID from the declaring descriptor. Inline members
SHALL remain owned by their containing object. It SHALL require the exact
schema-defined descriptor path, kind and declared local name for each
member and reject a missing, duplicate, misplaced or undeclared external
descriptor before any converter output is published. A generic XML asset
or coincidentally named directory SHALL NOT become an external descriptor.

#### Scenario: A Cube owns a separate DimensionTable

- **GIVEN** an ExternalDataSource with a standalone Table and Cube, a
  standalone DimensionTable declared by that Cube, and inline members
- **WHEN** the canonical source inventory is constructed
- **THEN** each standalone object's owner SHALL be its exact declaring
  object, and inline members SHALL retain their metadata identities and owner
- **AND** the dimension-table XML SHALL be accounted as metadata rather than
  an opaque asset of the source or cube

#### Scenario: The external descriptor's declaration is inconsistent

- **GIVEN** an external member with a missing descriptor, wrong kind,
  wrong local name, duplicate declaration or a descriptor without its
  schema-owned parent declaration
- **WHEN** the canonical inventory is built
- **THEN** it SHALL refuse instead of silently publishing an incomplete or
  incorrect metadata ownership graph

### Requirement: Managed forms of external-source members

The compiler and publication planner SHALL bind Form descriptors and managed
bodies to the exact declaring Table, Cube or DimensionTable, using the
owner-specific stored envelope and collection class. They SHALL preserve
the containing external-source graph, virtual table/type identities,
other service payloads and nonservice data when adding, editing, removing
or restoring forms. No external data-source connection shall be established.

#### Scenario: A nested external-source managed form is changed

- **GIVEN** a complete, schema-evidenced external-source owner and its declared
  managed Form on either supported platform profile
- **WHEN** the candidate first publishes or subsequently changes the form on
  File, PostgreSQL or MSSQL
- **THEN** its exact descriptor and body, registry owner/class, role/service
  state, XML roundtrip and inverse SHALL agree with the independent evidence,
  and repeat publication SHALL be a no-op

#### Scenario: Ownership or the physical envelope is not established

- **GIVEN** an orphan, misplaced or ambiguously declared form, a foreign
  reference, or an owner envelope/service layout without evidence
- **WHEN** the source or staged graph is validated
- **THEN** it SHALL refuse before publishing rather than using a different
  family's wrapper, discarding the form or changing unrelated EDS records

### Requirement: Existing external Table field membership

For a retained virtual Table the planner SHALL reconcile changes in its
declared inline Field membership with the complete source-bound Registry,
XDTO and EDB owner payloads. It SHALL preserve unrelated metadata,
DBNames, physical relations, data and all other source identities, without
connecting to the external data source. The checker SHALL distinguish a
proved membership transition from unclassified changes to the Table.

#### Scenario: A trailing field is appended and then removed

- **GIVEN** a complete measured existing Table and an otherwise unchanged
  Table descriptor with additional trailing Field records
- **WHEN** the candidate publishes the append and then restores the exact
  earlier descriptor using its ordinary guarded apply route
- **THEN** the logical Registry, XDTO and EDB owner payloads SHALL return to
  the independent initial projection, with all retained metadata identities,
  physical definitions and unrelated data unchanged
- **AND** the next identical apply SHALL be a no-op on both profiles and
  every qualified backend

#### Scenario: A field still has a retained metadata reference

- **GIVEN** a removed Field with an unresolved retained descriptor or Rights
  reference, a non-leaf Registry record, stale service preimage or an
  inconsistent membership identity
- **WHEN** the candidate plans the removal
- **THEN** it SHALL refuse before publication and retain the complete staged
  preimage; no guessed field removal, altered Rights body or orphaned
  Registry record SHALL be published
