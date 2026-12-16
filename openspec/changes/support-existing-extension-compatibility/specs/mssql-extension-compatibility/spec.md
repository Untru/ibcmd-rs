## ADDED Requirements

### Requirement: Preserve supported extension compatibility
The system SHALL preserve the compatibility and feature list of a supported
installed SQL extension during a nonstructural update on 8.3.27.2214.

#### Scenario: Existing extension using compatibility 8.3.22
- **GIVEN** a valid 217 manifest with storage format 80322 and a feature UUID
- **WHEN** a module edit is prepared
- **THEN** its regenerated manifest retains 80322 and the same feature list

#### Scenario: Unknown format or invalid feature list
- **GIVEN** a future compatibility or a header with inconsistent feature counts
- **WHEN** the extension is validated
- **THEN** validation fails before any SQL change
