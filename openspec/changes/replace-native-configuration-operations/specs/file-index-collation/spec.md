## ADDED Requirements

### Requirement: Encode complete configuration filename secondary runs

The File writer SHALL encode common secondary collation weights for CONFIG
family filenames using the evidenced ICU 4.6 run-compression rule. It SHALL
use the stored filename field's capacity and fixed physical key capacity,
without retaining the former 43-character sampling limit or truncating keys.
An unrepresented character or an overflowing physical key SHALL fail before
publication.

#### Scenario: Existing extension filenames exceed the old sample

- **GIVEN** the retained native extension fixtures contain FILES and staged
  CAS names of 48 through 76 characters
- **WHEN** the writer computes their keys and validates the original indexes
- **THEN** every complete key equals the native key, including compressed
  secondary weights and part number
- **AND** these names do not prevent obtaining a write session

#### Scenario: Invalid or unrepresented key

- **WHEN** a name exceeds the actual filename field or physical key capacity,
  or contains an unrepresented collation character
- **THEN** the writer refuses without changing the source or its backup
