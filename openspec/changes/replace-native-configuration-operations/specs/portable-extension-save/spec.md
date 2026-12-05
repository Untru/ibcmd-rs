## ADDED Requirements

### Requirement: Verified settled local CFE save

The system SHALL write the complete active stored extension graph as a
standalone CFE, preserving the original packed manifest and every addressed
logical payload, without invoking a platform executable or modifying the DB.

#### Scenario: Settled local extension

- **GIVEN** an admitted File, PostgreSQL or MSSQL settled local registry with an intact active image on a supported profile
- **WHEN** the caller saves the named extension with default selection or `--db` to a new destination
- **THEN** the verified complete CFE is published atomically and the database is unchanged

#### Scenario: Invalid or nonlocal input

- **GIVEN** a missing or ambiguous extension, unknown storage dialect, missing/corrupt CAS body, prepared or unsupported generation, remote session, or occupied destination
- **WHEN** the caller attempts the save
- **THEN** it refuses without publishing a partial artifact or modifying any existing file or database
