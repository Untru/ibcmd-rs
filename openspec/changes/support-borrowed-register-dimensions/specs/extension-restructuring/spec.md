## ADDED Requirements

### Requirement: Borrowed register dimensions in SQL extension updates

The updater SHALL preserve the existing storage of a main information register
when an extension adopts it with matching checked dimensions. The updater
SHALL verify the register, its dimensions and their controlled values against
the active main configuration and guard that snapshot through publication.

#### Scenario: Add an existing register and its dimensions

- **GIVEN** an installed extension and a matching main register with a checked dimension
- **WHEN** the extension adds that register and dimension with explicit base identities
- **THEN** the SQL plan records both identities in both directions without allocating new data tables or fields
- **AND** the preview does not modify the database

#### Scenario: Wrong owner or changed type

- **GIVEN** a dimension bound to a different owner or with a changed type
- **WHEN** the SQL update is prepared
- **THEN** the identity-only route refuses the change before any write
