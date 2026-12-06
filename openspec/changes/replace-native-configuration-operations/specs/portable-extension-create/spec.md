## ADDED Requirements

### Requirement: Native-semantic empty extension descriptor plan

The extension creation implementation SHALL derive a complete default
Configuration and Role graph using only the measured platform and
purpose layout, distinct caller-bound identities, typed defaults and the
unsigned descriptor semantics. It SHALL NOT publish the plan until the
manifest and storage-state acceptance conditions have been measured.

#### Scenario: Default root graph on either measured profile

- **GIVEN** a measured platform profile, explicit patch, customization or add-on purpose, valid generated name and unique fresh identities
- **WHEN** the pure creation planner builds the default extension graph
- **THEN** the complete root and role agree with native controls after replacing only the fresh identities, caller name and native volatile unsigned footer stamp
- **AND** no database or platform is opened.

#### Scenario: Refusal of an unclassified request

- **GIVEN** an unsupported profile, invalid identifier, reused identity or unclassified native creation semantics
- **WHEN** creation is requested
- **THEN** the planner or command SHALL fail closed before publishing any registry or CAS row.

### Requirement: Atomic portable extension creation

After native acceptance is independently proven, the local extension
create command SHALL publish the complete CAS graph and matching active
registry row atomically on File, PostgreSQL and MSSQL, preserving all
unrelated state and the existing licensing-data ownership boundary.

#### Scenario: Valid measured creation

- **GIVEN** a protected settled local infobase with a classified physical registry and CAS preimage and an accepted generated extension plan
- **WHEN** the native-free creation command executes
- **THEN** the registry and every required new CAS object SHALL become visible together and read back exactly as planned
- **AND** no platform executable is invoked.

#### Scenario: Unsupported state or failed mutation

- **GIVEN** a dirty pending generation, distributed or remote mode, ambiguous name, unclassified manifest or a failed readback
- **WHEN** the command is requested
- **THEN** it SHALL refuse or roll back without publishing a partial extension graph or changing unrelated records.
