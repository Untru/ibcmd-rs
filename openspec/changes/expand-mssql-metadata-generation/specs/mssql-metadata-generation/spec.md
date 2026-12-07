## ADDED Requirements

### Requirement: Existing metadata body admission

The MSSQL activation planner SHALL admit a compatible body of an existing
module, nested managed form, or template only when its typed owner, storage
role, and active and staged body layouts are proven.

#### Scenario: An existing nested form gets a new body

- **GIVEN** a staged body-only edit for an admitted managed form with a unique active parent
- **WHEN** online generation publication succeeds
- **THEN** a previously connected client keeps the original form and a new client sees the updated form

#### Scenario: The claimed body owner is unsupported

- **GIVEN** a staged form or template with an ambiguous owner, an unknown body role, or changed structural properties
- **WHEN** generation publication is requested
- **THEN** the planner refuses before writing metadata or changing the active generation

#### Scenario: An existing configuration module is selected from source

- **GIVEN** exact 8.3.27.2342 and a selected managed-application or external-connection module with a unique configuration module group
- **WHEN** source apply prepares the existing module
- **THEN** the module is bound to the same group in the held source and active database, and a missing or different group refuses before staging

#### Scenario: An existing extension form gets a new body on 8.3.27.2342

- **GIVEN** active and staged CAS manifests with storage format 80327 and a local native RAS registration bound to the target SQL database
- **WHEN** a compatible extension body is published in ONLINE mode
- **THEN** the extension registry advances to the new CAS root and existing sessions retain their loaded generation

#### Scenario: An extension target or format differs from the measured protocol

- **GIVEN** exact 8.3.27.2342 and a different physical registration, an unmeasured publishing mode, or an unsupported active or staged extension storage format
- **WHEN** extension publication is requested
- **THEN** the command refuses before publication

### Requirement: Shared measured stage budget

The activation planner SHALL enforce a measured maximum staged row count and
independent row-size, aggregate-byte, and metadata graph bounds.

#### Scenario: A measured body-only stage exceeds 128 rows

- **GIVEN** a stage within the measured row limit with supported existing bodies and matching preimages
- **WHEN** main-configuration activation is requested
- **THEN** the planner admits the stage subject to the selected mode's existing session and recovery requirements

#### Scenario: A stage exceeds one of the bounds

- **GIVEN** a stage beyond a supported row, byte, or metadata graph limit
- **WHEN** main-configuration activation is requested
- **THEN** the planner refuses before publication

#### Scenario: An initial 8.3 generation lists its service entries

- **GIVEN** no generation markers, a native staged map that adds exactly `root`, `version` and `versions`, and the required physical stage rows
- **WHEN** the planner validates the staged version map
- **THEN** the service entries pass the inventory check and every other key remains subject to the existing publication rules

### Requirement: Managed WORKER retains session generations

WORKER publication SHALL add a new generation beside the existing generation
before the verified worker handoff. A retained RAC session keeps its original
generation and new sessions use the published generation.

#### Scenario: An existing worker serves modules and a graphical template

- **GIVEN** one RAC session has loaded generation A and a body-only generation B is staged
- **WHEN** WORKER publishes the stage and replaces its owned worker
- **THEN** the original RAC session sees only A, a fresh session sees only B, and each reading uses one generation across all affected bodies
