## ADDED Requirements

### Requirement: File migrations consume typed record values

The File executor SHALL lower the shared ObjectPlan/TablePlan column mappings
and native defaults without interpreting SQL expressions. It SHALL validate the
actual held-descriptor input fields against the old lossless schema, preserve
copied scalar representations and nulls, and return complete owned target
definitions and records for the outer publisher's single atomic generation.

#### Scenario: A populated table adds, widens and removes fields

- **WHEN** an admitted typed plan changes a populated application's fields
- **THEN** named source values retain their Unicode, numeric, reference and date values
- **AND** added fields receive only their typed native defaults and folder predicates
- **AND** the final definition includes every target index and column in schema order

#### Scenario: A new table or tabular section is introduced

- **WHEN** a typed table plan marks a genuinely absent physical table as created
- **THEN** the prepared mutation contains the complete new definition and no source records
- **AND** an existing table with the same identity is rejected rather than overwritten

#### Scenario: A native declared index has more than sixteen keys

- **WHEN** the lossless File schema declares an index beyond a SQL Server renderer's key count
- **THEN** the File definition retains all native key columns and its uniqueness
- **AND** the File executor imposes only the actual native page-format bounds

#### Scenario: A late failure follows record migration

- **GIVEN** prepared application and configuration mutations in one private generation
- **WHEN** a later mutation or final source check fails
- **THEN** neither the application records nor configuration changes are published
- **AND** unrelated records and the prior recovery copy remain unchanged

#### Scenario: A value needs an unmeasured physical representation

- **WHEN** a typed default or conversion has no evidenced File representation
- **THEN** preparation refuses it precisely before publishing any table
- **AND** no SQL storage literal, fabricated value or native fallback supplies the missing rule
