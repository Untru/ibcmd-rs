## ADDED Requirements

### Requirement: Compare property changes on disposable databases

The driver SHALL distinguish each supported build and database engine,
check the staged and active data separately and record unavailable evidence.

#### Scenario: Change and repeat

- **GIVEN** a small public configuration and a marker row in its existing catalog
- **WHEN** a full or supported partial import is applied and repeated
- **THEN** the staged and active exports match the requested state
- **AND** the UUID and marker survive both operations

#### Scenario: Refused change

- **GIVEN** an applied configuration and its stored database snapshot
- **WHEN** an invalid input is refused with a diagnostic for the requested field
- **THEN** the operation writes nothing to the database
- **AND** the driver compares the complete snapshot and active export again

#### Scenario: Validate extension inputs before opening the adapter

- **GIVEN** the pinned base and CovCombined extension for the requested build
- **WHEN** case 72 checks the manifest, catalog roles, base UUID link and code lengths
- **THEN** an invalid pair fails before any adapter opens or database is created
- **AND** a valid pair records both catalog identities even if the adapter is unavailable
- **AND** the unavailable operation stays unchecked with empty states and exports

#### Scenario: Missing access or evidence

- **GIVEN** an unavailable adapter or unsupported operation
- **WHEN** the matrix is collected
- **THEN** that check stays unverified and cannot count as a pass
- **AND** cleanup of each created resource is checked independently

#### Scenario: Filtered measurement

- **GIVEN** a report with only some cases or profiles
- **WHEN** the report is rendered for review
- **THEN** all nine groups show the recorded outcomes and the unrun cases
- **AND** each group shows how many exports were compared at each stage
- **AND** the driver verdict and P0 counts remain separate
- **AND** replay filters identify the measured case without publishing local paths

#### Scenario: Compare inventory scope with database outcomes

- **GIVEN** a completed measurement and the same clean project and fixture revisions
- **WHEN** the public report includes the historical field map and the metadata kind map
- **THEN** XML observations and available read references are separate from database outcomes
- **AND** pilot field counts preserve verified refusals, unchecked cases and unrun cases separately
- **AND** a mismatched revision or unfinished identity check prevents the combined report

#### Scenario: Cleanup failure

- **GIVEN** a case with a completed comparison
- **WHEN** workspace removal is unverified or SQL database removal fails
- **THEN** the driver records the failed row and stops the matrix
- **AND** a successful comparison cannot override the cleanup failure
