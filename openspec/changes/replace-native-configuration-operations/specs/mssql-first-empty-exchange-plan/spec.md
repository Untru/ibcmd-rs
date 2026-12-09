## ADDED Requirements

### Requirement: Publish one empty ExchangePlan on the first SQL Server application

For SQL Server targets on 8.3.27.2214 and 8.5.1.1529, the first publication SHALL support one ordinary empty ExchangePlan in the measured standalone cohort. The publisher SHALL verify the complete descriptor, the empty registration content and the generated identities, and derive the Node relation, service caches and one current-node record from the held stage.

#### Scenario: Publish the measured current node

- **GIVEN** the compact valid ExchangePlan stage on an empty exact SQL Server target
- **WHEN** the caller applies the configuration
- **THEN** the publisher SHALL promote the stage and commit the generated Node definition, indexes and service postimages together
- **AND** the server-assigned rowversion and the entire typed seed SHALL be verified under the same transaction before commit
- **AND** subsequent export and settled apply SHALL preserve the published configuration and database state.

#### Scenario: Refuse a stage outside the measured SQL Server scope

- **GIVEN** a coarse target build, registered content, a mixed cohort or drift in the held storage
- **WHEN** the caller requests first publication
- **THEN** the publisher SHALL refuse before changing the held state.
