## ADDED Requirements

### Requirement: Recover a sealed PostgreSQL first metadata-only publication

The system SHALL recover a first PostgreSQL publication without
generated application tables or initial records using the exact staged
preimage sealed by the same publisher.

#### Scenario: Restore the original first stage

- **GIVEN** an admitted first publication and its sealed metadata-only preimage
- **WHEN** recovery holds the matching database, unchanged relation identities and exact published snapshot
- **THEN** recovery SHALL restore the source snapshot and stage in one transaction
- **AND** the publisher SHALL be able to apply the restored stage again
- **AND** unrelated relations SHALL retain their identity and contents.

#### Scenario: Refuse a changed publication or incomplete artifact

- **GIVEN** a later stage, changed physical state or incomplete artifact
- **WHEN** first-publication recovery is requested
- **THEN** recovery SHALL refuse before issuing writes.
