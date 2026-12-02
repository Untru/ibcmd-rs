## ADDED Requirements

### Requirement: Publish initial configuration-generated records as typed plan facts

An initial configuration publication SHALL represent every configuration-generated
application row of an admitted family as a typed value bound to its complete
created relation definition. File, PostgreSQL and MSSQL SHALL consume the same
facts and verify exact records, physical schema, indexes and configuration/service
postimages as one guarded publication. Missing, conflicting, unsupported or
unrepresentable data SHALL fail before publication, never silently create empty
tables or choose another backend.

#### Scenario: Empty and nonempty enumerations in first apply

- **GIVEN** a disposable empty active base and a valid supported staged configuration containing ordered enum value identities on a measured platform profile
- **WHEN** the tool derives and publishes the complete first-application plan without the installed platform
- **THEN** it creates each enum table, including the empty one, with its exact schema and indexes, inserts exactly the ordered reference and ordinal records, generates all corresponding service information, and verifies the complete postimage before committing

#### Scenario: Mixed first physical root ordering

- **GIVEN** a valid supported staged configuration contains enumerations together with Catalog and Document and their measured members
- **WHEN** the planner allocates initial physical names and registry/service entries
- **THEN** it preserves measured root and member ordering and bound child identities, with no family-local renumbering or duplicated reference encoding

#### Scenario: A generated record cannot be represented or targets the wrong table

- **GIVEN** an initial typed plan has an unsupported column layout, unknown target, duplicate key, missing identity or unmeasured source semantics
- **WHEN** an executor receives it or the planner derives it
- **THEN** it rejects it before changing any published configuration, service rows, schema or application data

### Requirement: Recovery validates exact generated records instead of requiring all created tables to remain empty

Recovery of a first publication SHALL be bound to the complete initial-generated
row postimage and the created physical generation, in addition to the existing
configuration, service and catalog proofs. It SHALL refuse changed, added or
missing application records, unbound/tampered artifacts and changed physical
definitions *before* any destructive operation. Existing empty-table artifacts
SHALL retain their exact empty-table guards.

#### Scenario: Recover the unchanged seeded first publication

- **GIVEN** a complete bound recovery artifact from a supported first apply and unchanged generated application records and physical identity
- **WHEN** the tool checks recovery under its complete publication locks
- **THEN** it restores the exact original preimage and removes only its own newly created generation, verifying the restored state and leaving unrelated data unchanged

#### Scenario: The created table has changed after first apply

- **GIVEN** a generated record changed or an extra application record was inserted, or a created relation/its bound schema was replaced or modified
- **WHEN** recovery is requested
- **THEN** the tool refuses without discarding any application records, changing configuration or service state, or consuming the recovery artifact

#### Scenario: A pre-existing empty-table recovery artifact is used

- **GIVEN** an authentic older artifact for a first publication with no generated records
- **WHEN** recovery validates the current created table
- **THEN** the original empty-table and physical-proof checks remain in force, and any records or missing proof prevent destructive recovery
