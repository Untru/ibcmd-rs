## ADDED Requirements

### Requirement: Independent command storage

The command codec SHALL preserve group, picture and type identities without
name lookups on physical read and write.

#### Scenario: Before indexing

- **GIVEN** a stored command with a forward reference
- **WHEN** the command is decoded and encoded without names
- **THEN** the referenced identifiers survive and the cache uses the group UUID

### Requirement: Command projection

The exporter SHALL decode each CommonCommand once, retain its typed state
until indexing and resolve names at the projection boundary.

#### Scenario: Renamed target

- **GIVEN** a command with an unchanged target UUID
- **WHEN** the completed index gives the target a new name
- **THEN** XML and EDT use the new name and import it as the original identity

#### Scenario: Unresolved named dependency

- **GIVEN** a command whose required target cannot be named
- **WHEN** the requested projection needs the missing name
- **THEN** projection fails and no partial result is published

#### Scenario: Explicit unknown group in a file import

- **GIVEN** a command with an explicit UUID absent from the model's group index
- **WHEN** a verified file import checks the staged configuration
- **THEN** the import fails before the database or its backup changes
- **AND** applying such a command already in storage also fails without changing either file
