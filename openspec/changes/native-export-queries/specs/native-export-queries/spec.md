## ADDED Requirements

### Requirement: Native export queries share the storage/export pipeline
The system SHALL serve export info/status/objects on supported storage backends without invoking native ibcmd. Native stdout and --out artifacts SHALL match measured native bytes. Custom editor APIs SHALL remain compatible.

#### Scenario: Unchanged status
- WHEN the current version inventory equals --base
- THEN stdout is empty, exit code is zero, and an explicitly requested output file contains only UTF-8 BOM.

#### Scenario: Windows export query payloads
- **GIVEN** export info or status is redirected from a Windows console
- **WHEN** the query writes to stdout
- **THEN** it SHALL use the console output code page with no BOM
- **AND** info SHALL translate its XML CRLF to CRCRLF and status SHALL terminate lines with CRLF
- **AND** explicit output files SHALL use UTF-8 with BOM, with CRLF for both XML and status

#### Scenario: Native incremental conflict
- WHEN drop-in export receives both --base and --sync
- THEN it SHALL fail before database access with native rc2 and the measured conflict text.
