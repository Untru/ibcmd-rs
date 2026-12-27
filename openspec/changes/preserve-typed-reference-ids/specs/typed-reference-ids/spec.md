## ADDED Requirements

### Requirement: Stored typed values
The IR SHALL retain reference identities and type patterns independently of index availability.

#### Scenario: Late type registration
- **GIVEN** a composite type and a stored reference pair
- **WHEN** the object is decoded before its target
- **THEN** it re-encodes with the same IDs and projects names once the index is complete

#### Scenario: Empty values
- **GIVEN** an empty reference, a typed empty reference, an empty string and an undefined value
- **WHEN** these values round-trip
- **THEN** their distinct representations are preserved

### Requirement: Reference validation
Projection SHALL reject an unknown local reference type or an enum value under another owner.

#### Scenario: Foreign enum value
- **GIVEN** a selected constant with a choice filter referencing another enum's value
- **WHEN** the exporter validates the selected descriptors
- **THEN** it reports the offending pair and writes no descriptors