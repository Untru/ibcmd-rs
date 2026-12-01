## ADDED Requirements

### Requirement: PostgreSQL executes the shared existing-publication plan

An applied PostgreSQL infobase SHALL apply admitted module-body changes
through the shared portable `plan_change` and `check_change` semantics,
without bootstrapping a replacement configuration or translating SQL Server
SQL. Its backend context SHALL derive real main/extension DBNames Node
allocations and registration-table records under the complete initial locks.
It SHALL bind profile, source/root, database identity, physical definitions
and preserved application/service data before publication.

#### Scenario: An existing module changes

- **GIVEN** an applied configuration and a valid same-inventory body stage
- **WHEN** own PostgreSQL apply runs with native tools absent
- **THEN** the shared planned configuration and mobile-version output SHALL publish atomically
- **AND** complete staged headers and preserved data/layout SHALL remain exact
- **AND** repeat SHALL be a checked no-op.

#### Scenario: Pending registration or unsupported metadata transition

- **GIVEN** real Node allocations, registration records or a transition outside the shared admitted branch
- **WHEN** apply plans the stage
- **THEN** it SHALL refuse before persistent mutation
- **AND** it SHALL preserve the source and stage.

### Requirement: Existing publication retains complete guarded recovery

Before mutation, PostgreSQL SHALL retain exact row/schema preimages and
physical layout bindings. Recovery SHALL verify the complete published
postimage, profile and layout/application bindings before restoration.
Concurrent writers, changed postimages, physical drift and failed writes
SHALL not leave a partially applied or restored configuration.

#### Scenario: Rehearsal, failure and recovery

- **GIVEN** an admitted existing-publication plan
- **WHEN** rehearsed or interrupted by a real SQL write failure
- **THEN** original configuration, stage, layout and application data SHALL survive
- **WHEN** its committed result is recovered without intervening changes
- **THEN** exact preimages SHALL be restored atomically.
