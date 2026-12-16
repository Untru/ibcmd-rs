## ADDED Requirements

### Requirement: Candidate-specific acceptance summary
The local reporting command SHALL account for every declared check by stable ID, candidate and fixture revision and SHALL fail for any unresolved mandatory check.

#### Scenario: Complete candidate
- **GIVEN** a checklist and matching exact, documented equivalent or expected refusal results
- **WHEN** the report is generated
- **THEN** each applicable check counts once with its context, evidence and result and the command succeeds

#### Scenario: Missing or conflicting measurements
- **GIVEN** a mandatory check with missing, stale, skipped, failed or contradictory results
- **WHEN** results are aggregated in any order
- **THEN** the check remains outstanding and the command fails without modifying the inputs

#### Scenario: Invalid scope
- **GIVEN** an empty required scope, duplicate expected ID or unjustified exclusion
- **WHEN** the checklist is read
- **THEN** the command rejects the input without publishing a successful summary

### Requirement: Offline evidence boundary
The command SHALL use the existing round-trip report only for the aggregate offline check.

#### Scenario: Successful file comparison
- **GIVEN** a passing round-trip report and no database receipt
- **WHEN** a database application is mandatory
- **THEN** the database row remains unconfirmed and the command fails

#### Scenario: Incomplete or changed file report
- **GIVEN** an empty, incomplete, changed or regressing round-trip report
- **WHEN** the aggregate comparison is required
- **THEN** the command fails without writing or replacing any evidence
