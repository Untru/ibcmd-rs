## ADDED Requirements

### Requirement: PostgreSQL apply inputs stay on one locked connection

The PostgreSQL apply executor SHALL read its four configuration/service row
tables, DBSchema and every SchemaStorage row on one connection. It SHALL
acquire their ACCESS EXCLUSIVE locks before the first data snapshot in its
serializable transaction. Snapshots SHALL retain native name/part, full int4
attribute bits, payload/declared size and timestamp microseconds with era.
An executor reading application records SHALL declare the full application
relation lock set before the transaction's first SELECT. Lock names SHALL
be validated against the server bound, safely quoted without case folding
and ordered consistently. The identifier-bound query SHALL complete while
idle. Catalog and relation reads SHALL have an exact SELECT row-count receipt
and retain their expected transaction state.

#### Scenario: Physical relation aliases and inventory drift

- **GIVEN** exact catalog names including distinct names with different case
- **WHEN** a snapshot owner acquires the declared lock set
- **THEN** it SHALL protect and compare those names without aliasing them
- **AND** full-inventory ownership SHALL reject differences in the discovered
  public relation inventory before reading configuration rows.

#### Scenario: A locked relation cannot provide its complete ordinary row set

- **GIVEN** a locked relation that is not an ordinary isolated table or has
  row-level protection enabled or forced
- **WHEN** the locked catalog is checked
- **THEN** the owner SHALL refuse the snapshot without changing visibility,
  permissions or row-protection configuration.

#### Scenario: A physical header changes without a payload change

- **GIVEN** a previously captured PostgreSQL configuration snapshot
- **WHEN** a timestamp, attribute, name, part or declared size changes
- **THEN** the locked preimage check SHALL reject the stale snapshot
- **AND** that owner SHALL refuse subsequent commit, even if the caller
  attempted to continue after the failed preimage check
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
BEGIN, LOCK TABLE and ROLLBACK SHALL require one exact completion tag and
the expected ReadyForQuery state, with no unexpected command rows. Cleanup
ownership SHALL be established before BEGIN is sent.

The owner SHALL bind its verified BEGIN to a private observed transaction
lifecycle identity and SHALL check that identity alongside active status
before admitting later preimages or completing verification. Ordinary query,
data and COPY receipts SHALL retain the identity. Direct transaction control
belongs to the owner, not to its trusted executor callbacks. An ambiguous
transaction-control receipt (including ROLLBACK TO, which shares the
ROLLBACK tag) SHALL invalidate ownership rather than certify continuity.
This is an ownership contract, not a restriction on the generic SQL client.

#### Scenario: A caller completes and starts a new transaction before publication

- **GIVEN** an owner bound to a verified BEGIN and its original lock set
- **WHEN** a normal caller lifecycle operation ends or restarts the transaction
  and the resulting ReadyForQuery is still or again active
- **THEN** the owner SHALL refuse further preimage certification or commit
- **AND** it SHALL close the unbound session rather than report that the new
  transaction retained the original locks.

#### Scenario: A command or read has an incomplete receipt

- **GIVEN** an incomplete or nonmatching command tag, inconsistent SELECT
  row count, or a lost transaction state
- **WHEN** the owner is acquiring locks or reading a snapshot
- **THEN** it SHALL stop before later reads, verify rollback when the
  transaction is still open, or close the unconfirmed session.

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
