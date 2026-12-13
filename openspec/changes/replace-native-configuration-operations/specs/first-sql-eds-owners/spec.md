## ADDED Requirements

### Requirement: Plan new external-source graphs on SQL using the verified service representation

On the exact supported PostgreSQL and SQL Server first-publication paths
the engine SHALL use the same external-source ownership, numbering and
service rules as the initial File planner. Virtual relations SHALL have no
physical data tables. The existing database executors SHALL retain their
preimage, transaction, catalog and schema checks. This capability does
not admit a new retained update or recovery shape.

#### Scenario: Multiple sources on an isolated empty SQL target

- **GIVEN** a new empty database at a measured build with only a language and supported external sources
- **WHEN** ibcmd-rs stages XML or an archive and applies it
- **THEN** all declared sources round-trip and the single shared parameters relation is created
- **AND** the service payloads match the same logical input and repeating apply leaves them unchanged

#### Scenario: A descriptor is missing or a build is not admitted

- **GIVEN** an incomplete owner graph or a build without exact first-publication support
- **WHEN** planning would require a new nested source
- **THEN** the request fails without publishing partial service data
