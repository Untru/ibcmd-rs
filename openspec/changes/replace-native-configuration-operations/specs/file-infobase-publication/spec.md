## ADDED Requirements

### Requirement: A batch publishes one file generation

The File writer SHALL support replacing multiple CONFIG-family tables in one
locked write session, one verified work copy and one publication. The backup
SHALL contain the complete database from before the batch. Single-table APIs
SHALL use the same publication path.

#### Scenario: Configuration, staging and service rows change together

- **GIVEN** a closed file infobase and replacements for CONFIG, CONFIGSAVE and PARAMS
- **WHEN** the caller publishes the batch
- **THEN** every requested table and its index read back exactly as requested
- **AND** unrequested tables retain their bytes and the backup is the complete pre-batch database

### Requirement: A failed batch preserves published generations

A failure in any target or in a final publication guard SHALL reject the
entire batch before replacing the database. It SHALL preserve an existing
backup and remove only work files owned by the failed attempt.

#### Scenario: A later target has invalid rows

- **GIVEN** two replacements, the second containing an invalid index key or duplicate row
- **WHEN** the first has been written into the private work copy and the second fails
- **THEN** the original database and its prior backup remain byte-identical
- **AND** no partial table publication or owned work file remains

#### Scenario: The final caller check refuses publication

- **GIVEN** a fully written and verified batch with an existing backup
- **WHEN** the final caller check refuses publication
- **THEN** all target tables remain at their pre-batch state and the existing backup remains unchanged

### Requirement: Tables retain disjoint physical ownership

The writer SHALL reject page ownership overlap with any original object or
another batch target, SHALL verify every requested table and index after the
last write, and SHALL compare all original pages outside the written union.

#### Scenario: Two requested tables grow

- **GIVEN** replacements that grow CONFIG and CONFIGSAVE
- **WHEN** the writer appends pages for both targets
- **THEN** their page ownership remains disjoint and both complete tables and indexes verify

### Requirement: Invalid batch shapes do not publish

The writer SHALL refuse an empty batch, duplicate target names, missing
tables and unsupported table layouts before publication. It SHALL retain
the existing lock, identity, permission and bounded-read checks and SHALL
not invoke external executables.

#### Scenario: A duplicate table request

- **GIVEN** a batch naming CONFIGSAVE twice
- **WHEN** the caller requests publication
- **THEN** the writer refuses and leaves the data file, backup and directory contents unchanged
