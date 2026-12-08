## ADDED Requirements

### Requirement: Existing File enumeration value order

The exclusive File publisher SHALL support the measured permutation of
existing EnumValue identities. It SHALL bind the complete old and staged
descriptors, current DBNames and DBSchema allocation, generated relation
and Registry/XDTO preimages, and atomically publish the new ordinal and
service order with the configuration. Retained value records, reference
bytes, relation definition and unrelated application records SHALL be
preserved.

#### Scenario: Existing enumeration values are reordered

- **GIVEN** a closed File database on 8.3.27.2214 or 8.5.1.1529 with an
  existing ordinary Enum and a verified physical and cache preimage
- **WHEN** an isolated permutation of its retained values is staged and
  exclusively applied
- **THEN** the new typed ordinal rows and affected cache order SHALL
  match the staged declaration, the previous generation backup SHALL be
  byte-identical to the preimage, and a settled repeat SHALL be a no-op.

#### Scenario: A proposed permutation has an unverified preimage

- **GIVEN** a drifted value record, relation identity, generated row or
  cache, or an unrelated change in the same stage
- **WHEN** the File publisher plans or applies the stage
- **THEN** it SHALL refuse without replacing the active File generation
  or its existing backup.
