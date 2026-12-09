## ADDED Requirements

### Requirement: Publish a compact first ExternalDataSource stage on PostgreSQL

On 8.3.27.2214 and 8.5.1.1529, the first PostgreSQL publication SHALL support the measured compact CF cohort with one ExternalDataSource, one Table, one Cube, one DimensionTable and one inline Function. The complete staged graph, descriptor identities, generated identities and service projections SHALL be verified before publishing within the existing transaction.

#### Scenario: Publish the measured compact CF

- **GIVEN** an empty PostgreSQL infobase and the measured compact CF loaded with the public configuration command
- **WHEN** the caller applies the first stage on an exact supported build
- **THEN** Config, the physical service relation and the complete Registry, DBNames, XDTO and EDB owner state SHALL be published atomically
- **AND** the source export and a settled repeat SHALL match the measured configuration and storage postconditions.

#### Scenario: Refuse an unproved first stage

- **GIVEN** a mixed or incomplete ExternalDataSource cohort, an identity collision, a changed physical preimage or an unmeasured service shape
- **WHEN** the caller applies the first stage
- **THEN** the operation SHALL refuse while retaining the staged rows and existing physical state.
