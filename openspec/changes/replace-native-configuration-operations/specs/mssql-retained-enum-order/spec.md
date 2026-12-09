## ADDED Requirements

### Requirement: Publish a retained enumeration permutation on SQL Server

On 8.3.27.2214 and 8.5.1.1529, ordinary exclusive SQL Server publication SHALL support an isolated reorder of the values of one existing enumeration. The publication SHALL retain the existing value identities and use the compiled enumeration and its schema to bind the exact physical ordinal rows and the affected service data.

#### Scenario: Reorder the same values in an existing enumeration

- **GIVEN** a settled SQL Server infobase on a measured build, a staged permutation of one existing enumeration, and the expected physical relation and ordinal rows
- **WHEN** the caller applies that stage with exclusive access
- **THEN** the tool SHALL update the existing ordinal rows and the stage and service data in one checked transaction
- **AND** the tool SHALL preserve the table identity, schema, value identities and unrelated records
- **AND** the exported descriptor SHALL have the staged value order and a repeat with no stage SHALL leave the database unchanged.

#### Scenario: Refuse an unproved relation or preimage

- **GIVEN** drift in the bound relation, ordinal rows or application state, or a permutation mixed with unrelated changes
- **WHEN** the caller requests publication through the retained enumeration route
- **THEN** the tool SHALL refuse publication without consuming the incoming stage or retaining a partial mutation.
