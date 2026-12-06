## ADDED Requirements

### Requirement: Discard a complete ordinary prepared main configuration

The own File, PostgreSQL and SQL Server command
`infobase config reset` SHALL discard the complete prepared main ConfigSave
only. It SHALL NOT publish configuration, repair an interrupted operation,
modify licensing or access state, or delegate to a platform executable.
The executor SHALL bind the complete held active and prepared physical
preimages, service rows and settled schema. It SHALL preserve all retained
data under the transaction or locked File publication proof.

#### Scenario: Discard a completed preparation

- **GIVEN** an ordinary complete active configuration or a blank base
- **AND** a complete prepared main configuration inventory and physical parts
- **WHEN** reset executes
- **THEN** only ConfigSave is emptied
- **AND** active configuration, service and schema data and other relations remain unchanged
- **AND** File publication preserves the exact pre-operation backup.
- **AND** a complete ordinary same-generation preparation can be discarded
  without treating it as an admissible apply.

#### Scenario: Native database versions counted prefix

- **GIVEN** an ordinary active or prepared native database `versions` row
  whose declared pair count describes a prefix of its complete physical pairs
- **WHEN** reset checks the complete held inventory
- **THEN** it includes every stored pair, including the uncounted tail
- **AND** the mandatory owner, complete physical names and service coverage
  still bind; invalid, incomplete or unbound pairs are not ignored.

#### Scenario: Empty preparation

- **GIVEN** a valid ordinary state with an empty ConfigSave
- **WHEN** reset repeats
- **THEN** it succeeds without a persistent change or a new File backup.

#### Scenario: Refuse unsupported or incomplete preparation

- **GIVEN** an unclassified active or interrupted generation, incomplete
  parts/version inventory, unclassified deletion effects, or a remote or extension target
- **WHEN** reset is requested
- **THEN** it refuses without changing the durable preimage.

#### Scenario: Fault or cancellation before commit

- **WHEN** validation, a SQL statement, cancellation or a final preimage guard fails
- **THEN** the durable preimage and prior File backup remain unchanged
- **AND** a missing or uncertain commit receipt is not reported as success.
