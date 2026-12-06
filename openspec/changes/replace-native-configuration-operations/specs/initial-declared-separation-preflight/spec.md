## ADDED Requirements

### Requirement: Strict declared separation preflight

The ordinary metadata planner SHALL distinguish measured declared separation
from ordinary non-separating common attributes using closed schema-owned
enums and a complete declared owner/reference census. It SHALL refuse any
unclassified declaration or required physical system transition before
publication, without modifying isolation, authorization or session state.

#### Scenario: Complete measured declaration

- **GIVEN** a first-configuration candidate with a measured independent or simultaneous separator and complete ordinary value/use parameter declarations
- **WHEN** the own planner validates its metadata
- **THEN** the read-only preflight identifies that mode and its required system lifecycle; first apply remains refused without a partial physical plan or metadata promotion

#### Scenario: Unclassified descriptor or incomplete declaration

- **GIVEN** an unknown separation/use enum, ambiguous content identity, absent or mismatched declared parameter, or unrepresented conditional or separation setting
- **WHEN** its metadata reaches the shared planner
- **THEN** the declaration fails closed before any physical publication and no target state is changed

#### Scenario: Ordinary common attributes

- **GIVEN** the independently measured ordinary non-separating shared-field cohort
- **WHEN** the own first application runs
- **THEN** existing ordinary schema/service behavior and mandatory checks are unchanged
