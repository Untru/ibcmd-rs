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

### Requirement: Populated publication retains the original physical generation

For admitted typed populated transitions, the PostgreSQL executor SHALL retain
the original tables in a reported, owned recovery namespace. It SHALL preserve
their original table, index and type identities, data multiplicity, values,
physical version, xmin and ctid. The new public generation SHALL follow the
measured PostgreSQL native copy/default/version policy. A retained declared
index's unavoidable public row/array types SHALL be explicitly reserved,
owned, sealed and verified, including their OID linkage and annotations.

#### Scenario: Populated string widening or an added string default

- **GIVEN** genuine staged metadata and application records in an affected table
- **WHEN** an admitted typed string transition is applied without native tools
- **THEN** copied values and multiplicity SHALL match the complete typed projection
- **AND** new version/default values SHALL follow the measured native policy
- **AND** service/schema/configuration output SHALL commit with application data once
- **AND** exact recovery SHALL restore the retained original generation and full source.

### Requirement: Explicit finalization preserves current committed public data

Recovery SHALL require the exact sealed public data and MVCC postimage.
Finalization MAY accept committed public data changes, but SHALL require the
sealed public object identities and persistent definitions, complete type
leases, and the unchanged retained originals. It SHALL capture the actual
current public row multisets and plain-table MVCC state under all initial
locks, drop only the verified owned retained generation, and verify those
actual public values and identities are unchanged before committing.

#### Scenario: Application writes after publication

- **GIVEN** an intact retained generation and committed writes to public tables
- **WHEN** exact recovery is requested
- **THEN** it SHALL refuse without modifying either generation
- **WHEN** explicit finalization is requested
- **THEN** it SHALL discard only the owned originals and their empty namespace
- **AND** it SHALL preserve all current public records and MVCC identities.

#### Scenario: Identity, definition or retained-original drift

- **GIVEN** a changed public object identity/definition or changed retained data/type lease
- **WHEN** recovery or finalization is requested
- **THEN** it SHALL refuse atomically before destruction.

#### Scenario: A global DDL callback is installed after publication

- **GIVEN** an intact resident generation and a later global PostgreSQL event trigger
- **WHEN** resident recovery or finalization is requested
- **THEN** it SHALL repeat the initial no-global-hook admission under its complete locks
- **AND** refuse before DDL or data mutation
- **AND** preserve both generations and data in unrelated schemas.

### Requirement: Physical publication does not orphan an exact active retained generation

Until typed successor chains are supported, an operation that would replace
the public physical generation SHALL refuse before mutation when an exact
own active lease binds its current identities and persistent definitions.
The lease SHALL bind the real database identity through the existing decoder,
generation/source/context, owner/closed ACL and postimage seal. Detection
SHALL not use an arbitrary count or namespace-prefix rule.

#### Scenario: Two consecutive populated string widenings

- **GIVEN** publication A retained its original and a genuine widening B is staged
- **WHEN** B would replace the exact public generation bound by A's own lease
- **THEN** it SHALL refuse with an actionable finalize/recover diagnostic
- **AND** public data, stage and retained originals SHALL remain unchanged
- **WHEN** A is explicitly finalized
- **THEN** B SHALL be publishable and recoverable through its own generation.
