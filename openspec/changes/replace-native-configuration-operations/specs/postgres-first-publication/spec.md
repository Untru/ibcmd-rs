## ADDED Requirements

### Requirement: PostgreSQL executes the shared first-publication plan

An uninitialized PostgreSQL infobase SHALL apply a complete staged
configuration through the shared portable planner, typed PostgreSQL DDL and
one owned transaction. It SHALL publish configuration, service rows and schema
together, verify every planned output before COMMIT, and run without native
ibcmd or a command-line SQL client. Existing non-target data and schemas SHALL
remain unchanged. An empty stage SHALL be a checked no-op on repeat.

#### Scenario: First apply and repeat without the platform

- **GIVEN** an own-created PostgreSQL infobase with a complete imported stage
- **WHEN** own config apply runs with native tools absent from PATH
- **THEN** ConfigSave SHALL become empty and all shared-plan outputs SHALL match
- **AND** newly created physical tables SHALL match their typed definitions
- **AND** a repeat with no new stage SHALL publish nothing.

#### Scenario: A postcondition or DDL operation fails

- **GIVEN** a publication transaction with complete physical preconditions
- **WHEN** DDL, row writing or final verification fails
- **THEN** all publication changes SHALL roll back.

### Requirement: First publication has an independent recovery artifact

Before the first persistent mutation the executor SHALL preserve exact
configuration/service/schema preimages in a new, complete recovery artifact.
Rehearsal SHALL execute and verify the full plan but roll the transaction back.
Recovery SHALL refuse a changed postimage or new application data rather than
overwrite later work, and SHALL restore the captured initial state atomically.

#### Scenario: Rehearsal and guarded recovery

- **GIVEN** a valid first-publication plan
- **WHEN** it is rehearsed
- **THEN** the complete original state SHALL remain after verification
- **WHEN** a committed first publication is recovered from its artifact
- **THEN** exact preimages SHALL be restored and owned new tables removed
- **AND** a modified postimage SHALL be refused before recovery writes.
