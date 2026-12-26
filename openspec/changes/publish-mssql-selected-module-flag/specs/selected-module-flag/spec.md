## ADDED Requirements

### Requirement: Publish the selected module flag on SQL Server

SQL Server apply on 8.5.1.1529 SHALL publish a selected change
of CommonModule.ClientOrdinaryApplication in either direction when the
held snapshot proves the owner, the fresh stamp and the isolated edit.

#### Scenario: Publish a pending flag

- **GIVEN** a retained module and a selected descriptor import with the opposite flag
- **WHEN** the checked publication commits
- **THEN** the active CF saved with --db contains the new value under the original UUID
- **AND** the generation advances, the stage is empty, unrelated data and schema survive and repeat apply makes no writes

#### Scenario: Refuse an unsupported mixed change

- **GIVEN** a staged flag and an additional unsupported change
- **WHEN** SQL Server apply checks the stage
- **THEN** the database retains its active generation, pending rows and unrelated data
