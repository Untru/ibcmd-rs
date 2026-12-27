## ADDED Requirements

### Requirement: Preserve service identities
A service row SHALL round trip without a name index.

#### Scenario: Forward references
- **GIVEN** handler module and method, ordered package links or a bot picture
- **WHEN** a supported row is decoded and encoded before indexing
- **THEN** the identities, link representations and order survive

### Requirement: Validate before publication
Export SHALL check selected command and service UUIDs after indexing.

#### Scenario: Multiple invalid references
- **GIVEN** selected rows with missing and wrong-kind UUID targets
- **WHEN** prepared sequentially or concurrently
- **THEN** diagnostics agree in source row and field order and nothing is published
