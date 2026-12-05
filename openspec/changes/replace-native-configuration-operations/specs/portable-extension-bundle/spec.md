## ADDED Requirements

### Requirement: Complete protected own extension directory export

The implementation SHALL export all admitted local extensions from one
protected storage generation into one complete directory bundle, with one
child per registry name, using the existing source codecs and without invoking
platform executables. It SHALL bind destination identity and complete source
tree before publication.

#### Scenario: Multiple extensions on supported profiles

- **GIVEN** an admitted local registry and complete active CAS graphs on File, PostgreSQL or MSSQL
- **WHEN** a directory bundle is exported
- **THEN** every selected extension has a complete hierarchical source child and the database is unchanged

#### Scenario: A late graph or destination failure

- **GIVEN** a corrupt graph, colliding names, or an occupied or changed output
- **WHEN** bundle export is attempted
- **THEN** no partial tree is published and no unrelated path or database state is changed

### Requirement: Atomic own extension directory import

The implementation SHALL validate the complete directory bundle and a
protected storage plan before publishing any extension changes. Independent
per-extension commits SHALL NOT be treated as a batch transaction.

#### Scenario: A later bundle child is invalid

- **GIVEN** a directory bundle with one valid and one invalid child
- **WHEN** the bundle is imported
- **THEN** the operation refuses without changing the registry, CAS or base configuration

#### Scenario: Complete batch publication

- **GIVEN** a complete supported bundle and an admitted target generation
- **WHEN** the batch is imported
- **THEN** all planned changes publish together, with unrelated state preserved and exact repeat verification

### Requirement: Immutable reference context for isolated compilation

The bundle compiler SHALL permit each genuinely changed child to compile in
an isolated own process against a single captured, lookup-only main
configuration reference projection. The private worker context SHALL have a
strict versioned canonical representation and exact SHA-256, with file and
parent identity rechecked before publishing a verified CFE candidate. It SHALL
not open a database or invoke a platform process, and MUST NOT replace the
parent's protected generation and source custody checks.

#### Scenario: Distinct children share the same immutable context

- **GIVEN** a protected main reference projection and two changed admitted CFE children
- **WHEN** the own worker compiles each child in a separate process using the same context bytes
- **THEN** both candidates use the exact reference facts and complete source verification, without inheriting process-local compiler state from the other child

#### Scenario: Invalid or changed private context

- **GIVEN** an unsupported context schema, duplicate key, wrong SHA-256, changed context path, or simultaneous XML context
- **WHEN** the isolated worker is invoked
- **THEN** it refuses before publishing a candidate and the database remains outside the worker's authority
