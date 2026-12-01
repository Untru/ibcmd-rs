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

### Requirement: PostgreSQL physical identifiers remain exact

Discovered PostgreSQL catalog identifiers SHALL retain exact case and be
safely quoted through locking, reads, fingerprints and recovery. Logical
native DDL names SHALL be converted explicitly at the renderer boundary.
Distinct physical names SHALL never be merged by case folding. Apply and
recovery SHALL compare the complete discovered relation inventory under
their initial locks before reading configuration preimages.

#### Scenario: Physical tables differ only by case

- **GIVEN** two physical tables whose quoted names differ only by case
- **WHEN** either table has a conflicting writer
- **THEN** apply and recovery SHALL refuse before publication
- **AND** their rows and recovery fingerprints SHALL remain distinct
- **AND** an unmodified pair SHALL remain usable without a case-alias ban.

#### Scenario: A relation appears after inventory discovery

- **GIVEN** a complete discovered public relation inventory
- **WHEN** a new relation exists by the locked inventory check
- **THEN** the transaction SHALL roll back before configuration snapshot reads.
