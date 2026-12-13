## ADDED Requirements

### Requirement: Read-only extension load preview

The loader SHALL calculate a stage plan without requesting direct-write
consent on verified profiles with measured storage formats.

#### Scenario: Preview without mutation

- **GIVEN** a verified write profile or 8.5.1.1529 with extension format 80324 or 80501
- **WHEN** a valid edit is submitted with `--dry-run` without `--allow-non-lab`
- **THEN** the loader returns a plan with executed false and leaves CAS storage unchanged

#### Scenario: Unsupported target

- **GIVEN** a mismatched RAS build or an unmeasured extension format
- **WHEN** a preview is requested
- **THEN** the loader refuses the plan before staging

#### Scenario: Mutation

- **GIVEN** missing write capability or missing direct-write consent
- **WHEN** the loader runs without `--dry-run`
- **THEN** it refuses before staging any rows
