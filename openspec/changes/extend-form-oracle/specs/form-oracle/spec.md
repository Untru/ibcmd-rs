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
- **THEN** the region retains its range of possible starts and no unconfirmed slot is published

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

### Requirement: Pilot

The pilot SHALL exercise controls and representative properties on one
build within forty native invocations, counting failures and retries.

#### Scenario: Preliminary measurement

- **GIVEN** a supported build and a writable marked directory
- **WHEN** a pilot runs
- **THEN** the table reports outcomes, diagnostic details and call timing
- **AND** no pilot observation enters the full collection

#### Scenario: Multiple builds

- **GIVEN** two requested builds
- **WHEN** a pilot starts
- **THEN** argument validation fails before writing files or invoking the platform
