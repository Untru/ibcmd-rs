## ADDED Requirements

### Requirement: Initial 8.5.1.1150 module publication without exchange plans

The drop-in command SHALL allow the measured initial five-row CommonModule change without registration writes only when the bound configuration explicitly declares no exchange plans, the module descriptor is unchanged and the SQL catalog proves the absence of both registration tables and node objects with sufficient visibility.

#### Scenario: An existing module changes without exchange plans

- **WHEN** a supported first five-row stage changes an existing module body and satisfies the metadata and SQL preconditions
- **THEN** publication creates a new generation and consumes the stage without touching registration tables

#### Scenario: Contradictory or incomplete evidence

- **WHEN** the registration pair is incomplete, visibility is insufficient or exchange metadata contradicts catalog absence
- **THEN** publication refuses before writing

#### Scenario: Catalog state changes before publication

- **WHEN** registration or node objects appear after planning
- **THEN** the publication transaction rejects the stale plan

#### Scenario: Registered configuration

- **WHEN** both registration tables exist
- **THEN** the existing three-node registration checks remain mandatory
