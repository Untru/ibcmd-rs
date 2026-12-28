## ADDED Requirements

### Requirement: First named installation on SQL Server

On a supported 8.3.27.2214 SQL Server database the tool SHALL prepare a
single named extension from XML or CFE and publish it only on exclusive apply.

#### Scenario: New extension

- **GIVEN** the applied main configuration and no registered extension
- **WHEN** named XML import or CFE load and exclusive apply succeed
- **THEN** a new session sees exactly one active extension at the supplied version
- **AND** the extension can subsequently be updated.

#### Scenario: Truncated container

- **GIVEN** the same applied main configuration
- **WHEN** the first CFE is truncated
- **THEN** the operation fails without stage, registration or main data changes.
