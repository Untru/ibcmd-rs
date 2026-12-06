## ADDED Requirements

### Requirement: Local declarative data separator inventory

The system SHALL list the names of declared separating common attributes
from one protected local main configuration generation. It SHALL NOT read
tenant values, user/session records or application data, change security
policies, modify the infobase or imply unmeasured native byte-output parity.

#### Scenario: Ordinary settled main configuration

- **GIVEN** an authorized local File, PostgreSQL or SQL Server target with a complete ordinary active configuration on a supported 8.3.27 or 8.5.1 profile
- **WHEN** the user requests `config data-separation list`
- **THEN** the own command lists only declared common attribute names with `DataSeparation=Separate`, in configuration order, one per UTF-8 line
- **AND** all infobase data remains unchanged

#### Scenario: Genuinely empty main configuration

- **GIVEN** both active and prepared physical main configuration inventories are empty
- **WHEN** the user requests the separator list
- **THEN** the command succeeds without emitting names or creating files

#### Scenario: Unclassified or unauthorized source

- **GIVEN** denied access, filtered relations, a prepared or malformed generation, unknown separation enum, mismatched descriptor identity or an unsupported authenticated application-session/remote target
- **WHEN** the command attempts to obtain the separator list
- **THEN** it refuses without emitting a partial inventory or changing the database
