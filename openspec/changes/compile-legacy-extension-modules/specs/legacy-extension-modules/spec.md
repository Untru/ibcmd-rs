## ADDED Requirements

### Requirement: Evidenced legacy module compilation

The compiler SHALL compile a module from an older XML source dialect only for a target storage and platform profile with independent evidence for that payload, while preserving the module source and all required container information.

#### Scenario: Supported legacy module and target

- **GIVEN** an evidenced module from a supported older XML source tree and an exact supported target profile
- **WHEN** the extension is compiled
- **THEN** the module body is produced and re-exported without changing the module source or its required metadata.

#### Scenario: Unknown dialect or unrelated unsupported payload

- **GIVEN** an unknown source dialect, target profile or unmeasured metadata or interface body
- **WHEN** compilation is requested
- **THEN** the unsupported part is rejected without publication.
