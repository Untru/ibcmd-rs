## ADDED Requirements

### Requirement: PostgreSQL apply inputs stay on one locked connection

The PostgreSQL apply executor SHALL read its four configuration/service row
tables, DBSchema and every SchemaStorage row on one connection. It SHALL
acquire their ACCESS EXCLUSIVE locks before the first data snapshot in its
serializable transaction. Snapshots SHALL retain native name/part, full int4
attribute bits, payload/declared size and timestamp microseconds with era.
An executor reading application records SHALL declare the full application
relation lock set before the transaction's first SELECT. Lock names SHALL
be validated against the server bound, safely quoted and ordered consistently.

#### Scenario: A physical header changes without a payload change

- **GIVEN** a previously captured PostgreSQL configuration snapshot
- **WHEN** a timestamp, attribute, name, part or declared size changes
- **THEN** the locked preimage check SHALL reject the stale snapshot
- **AND** dropping the unpublished transaction SHALL roll back its mutations.

#### Scenario: Schema and service preimages change

- **GIVEN** a captured configuration snapshot
- **WHEN** a service row or any DBSchema/SchemaStorage input changes
- **THEN** the locked preimage check SHALL refuse publication.

#### Scenario: An application writer commits before the full lock set

- **GIVEN** an affected application table identified before starting apply
- **WHEN** a competing writer holds it during the initial lock request
- **THEN** the apply transaction SHALL refuse without publishing changes
- **AND** a retry after that writer commits SHALL see its committed values
- **AND** the executor SHALL be able to assert that each affected relation
  was included in the original lock set.

### Requirement: PostgreSQL transaction completion follows protocol evidence

The protocol client SHALL validate ReadyForQuery's I/T/E status and SHALL
expose an unknown state while a command is undrained or disconnected.
The transaction owner SHALL require an active transaction before and after
its explicit postcondition callback. It SHALL require an actual COMMIT
completion tag and idle ReadyForQuery before reporting successful commit.

#### Scenario: A failed COMMIT reports ROLLBACK

- **GIVEN** a failed PostgreSQL transaction
- **WHEN** the server returns ROLLBACK and idle ReadyForQuery
- **THEN** the apply transaction owner SHALL refuse to report a commit.

#### Scenario: Verification, cancellation or panic interrupts publication

- **GIVEN** an uncommitted locked transaction
- **WHEN** verification fails, cancellation is observed or a callback panics
- **THEN** the transaction SHALL roll back
- **AND** an undrained or broken connection SHALL be closed to abort on the server.

#### Scenario: A caller already owns a transaction

- **GIVEN** a connection inside an existing transaction
- **WHEN** a new apply transaction is requested
- **THEN** it SHALL refuse before sending BEGIN or rolling back the caller's work.
