## ADDED Requirements

### Requirement: Export the complete settled local extension registry without the platform

`infobase config export all-extensions <directory>` SHALL select the
complete admitted ordinary local active registry and each exact reachable CAS
and base reference graph through one protected File or SQL read snapshot.
Each extension SHALL be exported in its measured source dialect with the
complete database-style manifest. Publication SHALL be all-or-nothing.

#### Scenario: Complete bundle or empty inventory

- **GIVEN** a settled ordinary local registry whose complete set of active images and base reference graph are valid
- **WHEN** a complete extension export is requested on File, PostgreSQL or SQL Server
- **THEN** the directory contains exactly the named complete source trees, or an empty directory for an empty registry
- **AND** no source data, registry properties or security settings are changed.

#### Scenario: Any incomplete or conflicting component

- **GIVEN** an ambiguous, nonlocal or unclassified registry, unsupported preparation, invalid destination name, incomplete child or changed publication witness
- **WHEN** a complete export is requested
- **THEN** no partial bundle is published and another destination is not overwritten.

#### Scenario: Optional report outside the protected bundle

- **GIVEN** a complete export with a requested report path
- **WHEN** the report aliases, belongs to, or could replace the destination tree or an existing file
- **THEN** the command refuses before reading the database or creating the report
- **AND** a separate new report uses the same protected report custody as named extension export.

### Requirement: Preserve named File export with the observed stored profile

Named File export SHALL retain the measured 8.3.27 prepared selection and
admit the settled active modern File image using the same held descriptor and
exact validated selected CAS. The observed profile SHALL determine the
output dialect unless an explicit matching dialect is supplied.

#### Scenario: Named File dialect selection

- **GIVEN** a valid selected File extension image on an admitted storage dialect
- **WHEN** the named export is requested with a matching or omitted platform selector
- **THEN** the complete tree is published without a second source open or native tool
- **AND** a conflicting explicit profile refuses before publication.
