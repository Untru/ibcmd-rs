## ADDED Requirements
### Requirement: Borrowed catalog section
Apply SHALL admit only the verified single-section addition for a UUID-linked borrowed catalog without extension storage.
#### Scenario: New section
- **GIVEN** a populated catalog borrowed by a verified local extension without its own table
- **WHEN** exactly one supported section is added
- **THEN** apply creates the native VT layout and preserves existing data and extension state
#### Scenario: Unproven change
- **GIVEN** an X1 table, uncertain identity, an unverified active or staged image, or another unverified edit
- **WHEN** apply evaluates the borrowed object
- **THEN** it refuses before writing
