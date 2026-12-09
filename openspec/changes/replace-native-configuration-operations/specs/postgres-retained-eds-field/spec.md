## ADDED Requirements

### Requirement: Publish one appended retained ExternalDataSource table field on PostgreSQL

Ordinary PostgreSQL publication on 8.3.27.2214 and 8.5.1.1529 SHALL support one measured nullable String field appended to an existing ExternalDataSource Table. The publisher SHALL bind the staged descriptor, its retained owner, the exact physical inventory and the complete cache preimages before committing the projected configuration and service rows together.

#### Scenario: Publish the isolated append on a settled database

- **GIVEN** the measured active Table and an isolated stage with one additional field and consistent version stamps
- **WHEN** the caller applies the stage
- **THEN** the publisher SHALL promote the descriptor and update its Registry, XDTO and EDB cache data in one transaction
- **AND** the original relation identities, schema, unrelated EDB data and application records SHALL stay exact.

#### Scenario: Reject an unproved change

- **GIVEN** a removal, a mixed descriptor change, or drift in the expected physical or service preimage
- **WHEN** the caller requests ordinary publication
- **THEN** the publisher SHALL refuse the unsupported change while preserving the staged configuration and the settled state.
