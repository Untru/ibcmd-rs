## ADDED Requirements

### Requirement: Native-free local extension list and info

`infobase config extension list` and `infobase config extension info --name`
SHALL read the complete active ordinary local registry on File, PostgreSQL
and MSSQL without invoking the platform, writing the database or reading
application data. They SHALL validate the active and next-generation
registry relation layout and physical census before exporting a result.
The result SHALL use the measured registry ordering, exact named lookup
and active CAS digest; prepared data SHALL NOT replace the active digest.
Malformed or ambiguous rows SHALL fail without partial stdout.

#### Scenario: Active and prepared extension state

- **GIVEN** a complete ordinary registry with two extensions and a prepared CAS
- **WHEN** listing extensions or querying the exact registered name
- **THEN** the output contains the measured registry fields and active digest
- **AND** the database and prepared state remain unchanged.

#### Scenario: Incomplete or filtered registry

- **GIVEN** an ambiguous row, nonordinary registry relation, next-generation state or unconfirmed SQL receipt
- **WHEN** the local inventory is requested
- **THEN** it fails before publishing any inventory output.
