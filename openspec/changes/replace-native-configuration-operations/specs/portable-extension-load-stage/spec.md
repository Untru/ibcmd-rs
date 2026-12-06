## ADDED Requirements

### Requirement: Own named CFE staging

The system SHALL stage a complete verified local named CFE in the existing
settled target generation without any native executable, preserving the
captured registry and active manifest identity and changing only the stage.

#### Scenario: Existing local extension with an intact nonstructural edit

- **GIVEN** a complete compatible CFE, an admitted existing local registry and an empty stage on a supported File, PostgreSQL or MSSQL profile
- **WHEN** the caller loads the named CFE
- **THEN** the complete changed namespace is staged atomically, other members and the applied configuration are unchanged, and an exact no-op creates no generation

#### Scenario: Invalid or stale input

- **GIVEN** an incomplete graph, different extension identity or profile, structural edit, unsupported scope, or a changed source or target generation
- **WHEN** the caller attempts the load
- **THEN** it refuses without partially staging or activating anything
