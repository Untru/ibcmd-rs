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

### Requirement: Historical owner selection
The historical audit SHALL measure 146 fields independently of the expanded
163-scalar selection and distinguish verified reads from transition outcomes.

#### Scenario: Reference with no transition oracle
- **GIVEN** pinned process and task owners
- **WHEN** running the historical audit
- **THEN** compare saved target UUIDs to native names and exported links
- **AND** report replacement and omission separately with missing witness status

#### Scenario: Broken selection
- **GIVEN** a missing reference control or ambiguous native target
- **WHEN** validating the historical selection
- **THEN** fail before publishing a report
