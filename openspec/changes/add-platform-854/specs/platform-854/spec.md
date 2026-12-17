## ADDED Requirements

### Requirement: File profile for platform 8.5.4

The CLI SHALL resolve 8.5.4 and 8.5.4.2072 to XML 2.22 and enforce the native compatibility boundary.

#### Scenario: Supported configuration

- **GIVEN** the subsystem corpus in Version8_3_27 compatibility mode
- **WHEN** it is loaded, applied and exported with the 8.5.4 profile
- **THEN** the XML dialect SHALL be 2.22 and generated service structures SHALL match the native file database

#### Scenario: Legacy load

- **GIVEN** the original Version8_1 configuration
- **WHEN** config load targets 8.5.4
- **THEN** the command SHALL refuse the incompatible mode before writing staged data
