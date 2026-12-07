## ADDED Requirements

### Requirement: Exact settled local extension property transition

The implementation SHALL construct the measured native-compatible property
transition from a complete protected active local registry preimage. Changes
SHALL be limited to explicitly requested measured fields and the admitted
physical update epoch, while preserving active CAS and unselected bytes.

#### Scenario: Measured flags and counted profile

- **GIVEN** a valid active envelope, bound physical rowversion and explicit measured property request
- **WHEN** the transition is planned
- **THEN** only the requested properties and measured prior-version stamp SHALL change
- **AND** the profile encoding SHALL preserve the evidenced wire grammar.

#### Scenario: Unclassified scope or generation

- **GIVEN** a contradictory, ambiguous, unsupported or incomplete registry state
- **WHEN** a property update is requested
- **THEN** the command SHALL refuse before publication.

### Requirement: Atomic local registry mutation without platform processes

File, PostgreSQL and MSSQL SHALL publish one verified selected registry
postimage under the respective existing exclusive custody mechanism.

#### Scenario: Exact selected active local extension

- **GIVEN** a settled admitted infobase and exact selected extension identity
- **WHEN** an explicitly requested measured property changes
- **THEN** the selected row and native epoch transition SHALL read back exactly
- **AND** all unselected rows, CAS, application data and schema SHALL remain unchanged.

#### Scenario: Failed preimage or publication receipt

- **GIVEN** a missing lock, drifted preimage, incomplete graph or failed postimage verification
- **WHEN** publication is attempted
- **THEN** the operation SHALL fail without claiming an unconfirmed rollback or partial success.
