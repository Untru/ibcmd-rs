## ADDED Requirements

### Requirement: Reproducible property controls

The measurement SHALL identify a property by concrete class, FieldId and
context, distinguish builds and operations, and report both coverage and gaps.

#### Scenario: Saved value without an update witness
- **GIVEN** a matching saved pair and no independent update example
- **WHEN** the report is generated
- **THEN** the read is measured and the update is not counted as verified

#### Scenario: Broken controls
- **GIVEN** a missing or duplicate expected field or a changed explicit zero
- **WHEN** the inventory is validated
- **THEN** the check fails without publishing a successful report
