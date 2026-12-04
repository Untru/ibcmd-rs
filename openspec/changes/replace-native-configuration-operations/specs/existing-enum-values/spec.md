## ADDED Requirements

### Requirement: Existing enumeration value order

The exclusive publisher SHALL apply a declared permutation of existing
EnumValue identities without changing their reference bytes or any unrelated
application record. It SHALL derive the expected old and new typed generated
rows from the bound Enum descriptor and actual DBNames/DBSchema allocation,
rewrite the corresponding Registry leaf order and XDTO value sequence, and
publish all changes atomically with the ordinary configuration generation.
It SHALL NOT treat EnumOrder rows as arbitrary user application records or
infer their table from name ordering.

#### Scenario: The existing values change order

- **GIVEN** an applied Enum with three or more values, exact declared
  UUIDs and a complete measured physical table and cache preimage
- **WHEN** its values are permuted in the source and exclusively applied,
  then restored to the original order
- **THEN** the generated order records, Registry and XDTO SHALL match the
  respective source projection; identities, descriptor properties, other
  tables and rows SHALL remain unchanged
- **AND** a repeat SHALL be a no-op on both profiles and all three backends

#### Scenario: A seeded relation or cache is stale

- **GIVEN** a mismatched physical allocation, drifted generated row, unknown
  value identity, stale Registry/XDTO group or non-permutation descriptor
- **WHEN** the permutation is planned or published
- **THEN** the publisher SHALL refuse before changing the active generation
  and preserve all preimages and recovery obligations

### Requirement: Existing enumeration value membership addition

The publisher SHALL support adding fresh EnumValue identities in any
declared order, retaining the exact existing value descriptors and physical
allocation. It SHALL validate all existing generated rows and registry
records, insert only new bound reference rows, and publish the resulting
ordinal sequence, Registry and XDTO with the configuration generation.
Recovery SHALL restore the exact previous state only after validating the
published postimage and proving that removing newly inserted identities
cannot affect subsequently written application data.

#### Scenario: Insert and reorder values in an existing enumeration

- **GIVEN** an existing enumeration, including an empty enumeration, with
  exact schema, cache and typed generated records
- **WHEN** the source adds distinct values and optionally changes retained
  value order
- **THEN** the full resulting value sequence and caches SHALL match the
  source projection, with all prior reference bytes preserved
- **AND** unrelated application data and configuration members SHALL remain unchanged

#### Scenario: The new identity aliases retained metadata or recovery is stale

- **GIVEN** a new value identity colliding with a retained metadata identity,
  altered existing value metadata, or a changed recovery postimage
- **WHEN** the publisher plans, applies or recovers the addition
- **THEN** it SHALL refuse the unproven transition without publishing a partial change

### Requirement: Existing enumeration value reduction

The publisher SHALL derive removed value identities from the complete old
and effective Enum descriptor, preserving retained UUIDs and metadata. It
SHALL remove their generated relation records and Registry/XDTO memberships
and atomically apply the documented data conversion to each affected
schema-owned reference field: a purely enumeration-typed field becomes an
empty reference, and a union-typed field becomes Undefined. It SHALL bind
the reference type, not match arbitrary binary values by UUID alone. It
SHALL keep unrelated fields and records unchanged, validate retained
metadata dependencies and preserve physical uniqueness constraints. Recovery
SHALL restore the exact previous generated rows, reference fields and
configuration generation; a changed or foreign postimage SHALL refuse.

#### Scenario: Remove values with and without stored references

- **GIVEN** retained enumeration values and schema-bound fields of simple,
  typed union and multiple-reference union types with populated data
- **WHEN** the staged configuration removes one or all values, optionally
  reordering or adding values
- **THEN** only matching active references SHALL become the documented empty
  reference or Undefined; surviving value identities and selected unrelated
  types SHALL remain unchanged
- **AND** the generated rows and service caches SHALL match the effective
  descriptor; recovery SHALL preserve the complete original data

#### Scenario: Referential or uniqueness conflict

- **GIVEN** retained metadata references or data that cannot be converted
  without violating the physical type or unique key constraints
- **WHEN** the publisher plans or applies the reduction
- **THEN** it SHALL refuse before committing any partial configuration or
  application-data change
