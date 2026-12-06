## ADDED Requirements

### Requirement: General tables share configuration publication

The File storage backend SHALL read typed native fields and apply replacement
records, table definitions and removals together with CONFIG-family changes
in one locked, verified private generation. It SHALL preserve nullable fields,
row-version bytes, decimal precision, blob content and unrequested records.

#### Scenario: Schema and configuration change together

- **GIVEN** replacements for CONFIGSAVE, DBSCHEMA and SCHEMASTORAGE
- **WHEN** the caller publishes one batch
- **THEN** all requested records and indexes verify after the last write
- **AND** the backup contains the complete pre-batch file

### Requirement: Table definitions and indexes remain consistent

Creating, replacing or dropping a table SHALL update the native root table
descriptions in the same generation. Every supported index SHALL contain
exactly the live records in key order, including duplicate nonunique keys.
Unknown field or key encodings SHALL fail before publication.

#### Scenario: A new table grows and changes shape

- **GIVEN** a new table with binary and numeric indexes and blob data
- **WHEN** the caller creates, grows and replaces its definition
- **THEN** the complete requested records and every index read back correctly
- **AND** unrelated configuration records retain their bytes

#### Scenario: A later mutation fails

- **GIVEN** an existing database and backup with multiple requested mutations
- **WHEN** a later mutation has an invalid field or duplicate unique key
- **THEN** the database and previous backup remain byte-identical
- **AND** only this attempt's work files are removed

#### Scenario: A stored unique index has duplicate live keys

- **GIVEN** a unique index declaration and duplicate keys for live records
- **WHEN** the physical index is verified before or after publication
- **THEN** verification rejects the inconsistent index even if its stored
  key/record pairs agree with the records

#### Scenario: Empty index structure disagrees with the definition

- **GIVEN** an empty live-record set and an index whose stored key width
  disagrees with its declared width, or whose pages are shared with another
  descriptor or tree in the same index object
- **WHEN** the physical indexes are verified
- **THEN** verification rejects the inconsistency independently of row count

#### Scenario: A mutation targets an unclassified stored descriptor

- **GIVEN** a general table with malformed field precision, unknown layout
  flags or conflicting description sections
- **WHEN** the caller requests a mutation that would interpret or replace that
  descriptor
- **THEN** it fails before creation of a private work file
- **AND** the original database and backup remain unchanged
