## ADDED Requirements

### Requirement: Existing File HelpSearch Index Invalidation

The tool SHALL preserve the master HelpSearch index's exact retained documents when it publishes a supported existing Help body update on File. It SHALL invalidate only documents whose exact schema-owned Help asset no longer has the indexed version. Replaced master streams SHALL be published in the same atomic File operation as the staged configuration.

#### Scenario: Selected Help body changes

- **GIVEN** an applied ordinary File configuration with complete master HelpSearch streams and a selected update of an existing Help body
- **WHEN** the tool applies the staged update
- **THEN** each stale document is removed, surviving documents keep their IDs, titles and literal and stored linguistic positions, and per-SHA shards and existing streams outside the declared Language set remain unchanged
- **AND** repeating the completed apply leaves the index unchanged

#### Scenario: Stable fingerprint contradicts the physical body

- **GIVEN** a master document whose indexed Help version matches the active asset and a staged Help body with different inflated bytes under that same version
- **WHEN** the tool prepares the File publication
- **THEN** the tool refuses the inconsistent stage before writing the File infobase

#### Scenario: Incomplete or invalid master streams

- **GIVEN** a declared language with a partial or malformed master HelpSearch stream set
- **WHEN** an admitted Help change requires checking the index
- **THEN** the tool refuses publication without changing the active configuration, stage, or Files table
