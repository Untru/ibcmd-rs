## ADDED Requirements

### Requirement: Separate compatibility from platform support
The system SHALL admit supported extension operations on platforms starting
at 8.3.27 without checking compatibility against a list of modes.

#### Scenario: Preserve the installed mode
- **GIVEN** a valid extension manifest on a supported platform
- **WHEN** an update is prepared
- **THEN** its compatibility value and feature list are preserved even for a mode not listed in a platform profile

#### Scenario: Invalid input
- **GIVEN** a nonnumeric compatibility, bad feature count or malformed digest
- **WHEN** the manifest is validated
- **THEN** validation fails before publication

#### Scenario: Unsupported platform operation
- **GIVEN** a platform below the minimum or a profile without write support
- **WHEN** publication is requested
- **THEN** the operation is refused for every compatibility value
