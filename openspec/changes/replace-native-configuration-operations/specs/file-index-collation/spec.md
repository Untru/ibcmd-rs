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

### Requirement: Initialize File en_US with measured physical collation

The File creator SHALL use the measured en_US physical layout for explicit
`--locale=en_US` creation. The writer SHALL encode its measured Latin
filename and ordinary string keys with the same primary weights and
secondary compression as the native en_US indexes.

#### Scenario: Explicit en_US File creation

- **GIVEN** File creation on the measured 8.3.27.2214 or 8.5.1.1529 profile
- **WHEN** the user selects `--locale=en_US`
- **THEN** the physical root locale and `Params.locale.inf` both equal en_US
- **AND** the service indexes agree with the stored rows without launching the platform.

#### Scenario: Unrepresented en_US key

- **GIVEN** an en_US File database
- **WHEN** a write includes an unrepresented collation character or an overflowing key
- **THEN** the operation refuses before replacing the source or its backup.
