## ADDED Requirements

### Requirement: Compile named external-source members in a new configuration

The base-free descriptor compiler SHALL bind each Table and Cube named by an
ExternalDataSource and each DimensionTable named by a Cube to its indexed
file and owner. It SHALL preserve the generated type identities, inline
functions, fields, resources and references represented by the source.
This operation SHALL neither contact the external system nor authorize
schema publication or patching identities in a retained dimension table.

#### Scenario: A new configuration contains a measured external-source graph

- **GIVEN** a complete set of measured XML descriptors on 8.3.27 or 8.5.1
- **WHEN** ibcmd-rs builds a new CF or stages a new file configuration
- **THEN** re-export reproduces the same source descriptors and identities
  including members stored in separate files
- **AND** generated internal dimension-field identifiers are unique and
  distinct from the declared identities

#### Scenario: A named member has no matching descriptor

- **GIVEN** a missing member, wrong owner, duplicate identity, foreign
  namespace or a property that cannot be represented by the descriptor
- **WHEN** ibcmd-rs validates the input graph
- **THEN** the operation fails before publishing an archive or database change
