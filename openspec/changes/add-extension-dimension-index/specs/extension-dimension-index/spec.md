## ADDED Requirements

### Requirement: Create a measured secondary key for a new register

On MSSQL 8.3.27.2214 the extension planner SHALL retain the primary key and
create a numbered unique nonclustered key for a new own nonperiodical,
independent information register with a single nonleading dimension set to
Index. It SHALL reject unmeasured layouts before publishing any data.

#### Scenario: Fourth dimension of a seven-dimensional register

- **GIVEN** a new register with seven dimensions and nine resources
- **WHEN** the fourth dimension alone has ordinary indexing
- **THEN** the planner allocates a separate ByDims number for its identity
- **AND** the primary dimension order is unchanged
- **AND** the secondary key contains dimensions 4, 1, 2, 3, 5, 6, 7 in that order

#### Scenario: Unsupported shape or profile

- **GIVEN** an indexed resource, a leading or multiply indexed dimension, additional ordering, an unmeasured profile or an existing key edit
- **WHEN** planning the change
- **THEN** it fails before staging or publishing any new schema or data

#### Scenario: A report accompanies the register

- **GIVEN** the same indexed register and a new Report descriptor
- **WHEN** the extension is compiled and validated
- **THEN** the planner SHALL retain the secondary key and treat the report as metadata without a table
- **AND** root correspondence, source verification and unknown path refusal remain required
