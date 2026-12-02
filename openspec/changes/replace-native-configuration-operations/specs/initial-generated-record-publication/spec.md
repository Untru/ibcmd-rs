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


### Requirement: Seal SQL Server destructive recovery before the actual commit

A SQL Server first publication SHALL use one dedicated TDS connection for
publication, final physical catalog capture, durable exclusive recovery sealing
and COMMIT. The callback SHALL run only with XACT_STATE=1 and @@TRANCOUNT=1,
and the same state/session/database SHALL be checked again before COMMIT.
The complete response SHALL confirm the same session/database and no remaining
transaction. Uncertain completion SHALL be reported as unknown, not unchanged.
The ordinary dry-run and rehearsal SQL and prior v1 artifacts SHALL be retained;
a rehearsal or absent proof SHALL NOT create an executable recovery script.

#### Scenario: Durable artifact capture fails before COMMIT

- **GIVEN** the first publication has checked all data and schema postconditions
- **WHEN** transaction-held catalog capture or exclusive durable artifact writing fails
- **THEN** the same dedicated connection rolls back and closes without entering COMMIT
- **AND** no later pooled connection is used as a substitute for the precommit proof

#### Scenario: Metadata changed after an initial publication

- **GIVEN** a generated table has a different object identity, creation time, persistent table/column/index catalog fact, physical partition identity, permission, constraint, trigger, dependency or extended property
- **WHEN** the guarded restoration runs under all generated table locks
- **THEN** it refuses before any DELETE or DROP, preserving configuration and application records
- **AND** missing metadata/security visibility refuses rather than treating hidden facts as absent

#### Scenario: First publication encounters unrepresented callbacks

- **GIVEN** complete callback metadata is visible but a core DML, database DDL or server DDL callback exists
- **WHEN** a first publication or its destructive recovery validates the physical environment
- **THEN** it refuses before mutations without changing callbacks or grants
- **AND** database VIEW DEFINITION and security/role visibility, and server-wide definition/security visibility supported by that DBMS version, are explicit credentials requirements


#### Scenario: Later offset or extension rows invalidate first recovery

- **GIVEN** the first-publication recovery was sealed with its original YearOffset row cardinality/value and empty extension-state tables
- **WHEN** a later YearOffset value/cardinality or any applied/staged extension row differs
- **THEN** the same reusable transaction-held row guard used for publication rejects recovery before persistent writes
- **AND** all original configuration, schema, application and later extension rows remain unchanged
- **AND** both a present offset value and an absent offset row are compared exactly
- **AND** historical v1 script files remain unchanged, without claiming the additional v2 row-state guarantees
