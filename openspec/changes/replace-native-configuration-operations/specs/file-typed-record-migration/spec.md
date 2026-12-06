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
- **AND** a newly defined empty records object remains unwritten at counters zero/zero until its first records are stored

#### Scenario: A native declared index has more than sixteen keys

- **WHEN** the lossless File schema declares an index beyond a SQL Server renderer's key count
- **THEN** the File definition retains all native key columns and its uniqueness
- **AND** the File executor imposes only the actual native page-format bounds

#### Scenario: A late failure follows record migration

- **GIVEN** prepared application and configuration mutations in one private generation
- **WHEN** a later mutation or final source check fails
- **THEN** neither the application records nor configuration changes are published
- **AND** unrelated records and the prior recovery copy remain unchanged

#### Scenario: A rebuilt File table generates native record versions

- **GIVEN** populated records whose physical order differs from primary-ID and code index order
- **WHEN** the typed rebuild omits the generated row-version column from its copy mapping
- **THEN** both eight-byte version portions use the new data object's generation and zero-based physical live-record ordinal
- **AND** the new records object receives exactly one initial content generation
- **AND** deleted slots do not consume an ordinal and the wire ordinal is checked without an arbitrary record limit
- **AND** an explicitly mapped source row-version retains its original bytes

#### Scenario: Multiple populated tables regenerate their own record versions

- **GIVEN** two populated table rebuilds both require generated record versions
- **WHEN** the admitted typed transition prepares the measured File rebuild
- **THEN** each table independently starts its physical live-record ordinal at zero
- **AND** both version portions use that table's new data-object generation and ordinal
- **AND** a copied source version in another table remains byte-for-byte unchanged
- **AND** cancellation, corrupt source indexes, stale snapshots or a late failure publish no table and preserve the previous recovery generation

#### Scenario: Native empty dates differ from inapplicable folder values

- **WHEN** a typed rebuild adds a Date column to main or section records
- **THEN** its applicable empty default is exactly seven zero bytes
- **AND** an inapplicable folder-predicated value is NULL
- **AND** existing nonempty dates remain unchanged without a SQL date offset

#### Scenario: A value needs an unmeasured physical representation

- **WHEN** a typed default or conversion has no evidenced File representation
- **THEN** preparation refuses it precisely before publishing any table
- **AND** no SQL storage literal, fabricated value or native fallback supplies the missing rule
