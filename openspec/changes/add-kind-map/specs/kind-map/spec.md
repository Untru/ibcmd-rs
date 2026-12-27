## ADDED Requirements

### Requirement: Profile-specific evidence inventory

The inventory SHALL keep the original 49 kinds and distinguish saved read
expectations, incomplete inputs, refusals and missing operation evidence.

#### Scenario: A source build is unknown

- **GIVEN** a positive generator observation without an exact version
- **WHEN** a combined fixture supplies an example of that kind
- **THEN** the example has the fixture build and the observation stays unversioned

#### Scenario: A control is missing or duplicated

- **GIVEN** an inventory with a missing or repeated kind or a wrong fixture profile
- **WHEN** a report is requested
- **THEN** validation fails before creating or overwriting any report

#### Scenario: No equal saved example exists

- **GIVEN** a valid profile without a matching proven variant in the equality baseline
- **WHEN** a report is requested
- **THEN** the kind remains visible with a missing reference and no inferred successful operation
