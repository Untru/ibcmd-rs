## ADDED Requirements

### Requirement: Native-free main metadata consistency check

`infobase config check` SHALL examine the effective main configuration on File,
PostgreSQL and MSSQL without invoking any platform executable. The read SHALL
bind Config and ConfigSave to one consistent snapshot. A complete prepared
configuration SHALL be checked without applying or discarding it. The operation
SHALL validate row assembly, the versions inventory and the metadata descriptor
graph, and SHALL report inconsistent or unclassified state instead of accepting
it. This is a metadata integrity check, not compilation of BSL. The check SHALL
not modify the infobase or create an export directory. Extension checking and
recovery of interrupted operations require their own measured contracts.

#### Scenario: Empty, prepared and applied configurations

- **GIVEN** an empty created database or a valid prepared or applied configuration
- **WHEN** the operator checks the main configuration with or without `--force`
- **THEN** the command succeeds and the database and preparation remain unchanged

#### Scenario: A descriptor is missing from the effective configuration

- **GIVEN** a stored or prepared configuration whose inventory declares a missing descriptor
- **WHEN** the operator checks the main configuration
- **THEN** the command fails with an integrity diagnostic and leaves every row unchanged

#### Scenario: No fallback to a different target

- **GIVEN** an extension, remote target or unclassified incomplete operation
- **WHEN** the operator requests a local main-configuration check
- **THEN** the command refuses the unsupported target or state without rewriting it
