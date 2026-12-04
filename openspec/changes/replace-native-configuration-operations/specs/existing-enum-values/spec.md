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
