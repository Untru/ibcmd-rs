## ADDED Requirements

### Requirement: Establish first File service state for multiple nested sources

An initial File application on a measured exact build SHALL identify each
declared external Table, Cube and DimensionTable before reading the owner.
It SHALL enforce the descriptor, type, reference, virtual relation and
service rules on the complete graph. EDBT allocation SHALL visit owners in
UUID order. The names and XDTO service streams SHALL use their measured
declaration and type phases.

#### Scenario: Independent nested sources on an empty File database

- **GIVEN** an empty measured File target, one language and a complete staged set of external sources
- **WHEN** the operator applies the configuration
- **THEN** DBNames, SI contents and owner payloads reproduce the measured allocation and content
- **AND** readback preserves all source files and repeating apply preserves the result

#### Scenario: Missing child or conflicting identity

- **GIVEN** a missing descriptor, duplicate identity, mixed unmeasured cohort or unsupported service shape
- **WHEN** the planner examines the first stage
- **THEN** it refuses publication without modifying the File database
- **AND** the generic, recovery and SQL routes retain their separate admission rules
