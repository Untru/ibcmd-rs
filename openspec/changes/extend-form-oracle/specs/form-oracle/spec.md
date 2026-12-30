## ADDED Requirements

### Requirement: Catalogue inventory

The planner SHALL assign every feature a disposition independent of host count.

#### Scenario: Unmapped interface

- **GIVEN** an interface property missing from the reference matrix
- **WHEN** the offline plan is generated
- **THEN** its key occurs once with its planned hosts or a reason for exclusion

### Requirement: Differential evidence

The runner SHALL compare matched controls and variants and retain only
unambiguous measurements as wire mappings.

#### Scenario: Repeated list elements

- **GIVEN** multiple equally good alignments after insertion
- **WHEN** the evidence is assembled
- **THEN** the result is ambiguous and no wire mapping is published

#### Scenario: Unsafe work directory

- **GIVEN** an occupied directory without an oracle marker
- **WHEN** collection starts
- **THEN** the runner refuses before writing files or starting a native process

### Requirement: Reproducibility

The builder SHALL reproduce identical bytes from saved observations.
Verification SHALL compare isolated measurements with collected results
and matching reference data.

#### Scenario: Batch interference

- **GIVEN** a sampled value that changes in isolation
- **WHEN** verification runs
- **THEN** the difference identifies the affected feature and verification fails
