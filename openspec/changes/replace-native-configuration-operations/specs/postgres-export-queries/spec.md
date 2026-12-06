## ADDED Requirements

### Requirement: Native-free PostgreSQL main configuration export queries

`infobase config export info`, `status` and `objects` SHALL support the
main configuration on PostgreSQL through the existing built-in client and
shared inventory, comparison and selected-object writer. They SHALL preserve
the existing File/MSSQL native stdout, file, BOM, object-selection and exit-code
contracts. All CONFIG and CONFIGSAVE input reads SHALL hold an access-share
lock in one read-only repeatable-read transaction before reading rows or
inventory; the published view SHALL follow the shared main export semantics.
The selected tables SHALL be ordinary local relations without inheritance or
row-level security; a different catalog shape SHALL be refused before reading
configuration rows.
When a compatibility probe supplies the rows, the query SHALL consume exactly
that captured generation instead of reading a second generation. The candidate
SHALL not invoke an external SQL client or platform process. Database rows
SHALL remain unchanged for both success and failure.

#### Scenario: Inventory and status from one effective generation

- **GIVEN** a PostgreSQL database with a valid active or complete prepared main configuration
- **WHEN** `export info` or `export status --base` is requested
- **THEN** the shared native inventory is emitted or compared, with the existing stdout and explicit output bytes
- **AND** the effective generation used for implicit version selection is the same generation the query reads

#### Scenario: Empty versus malformed implicit-format source

- **GIVEN** an actually empty published main configuration without a platform setting
- **WHEN** the query resolves its format
- **THEN** the shared default format SHALL be selected and the empty snapshot retained
- **AND** a nonempty source whose root is missing SHALL fail instead of being interpreted as empty

#### Scenario: Selection of objects

- **GIVEN** a valid PostgreSQL main configuration and a nonempty object selection
- **WHEN** `export objects` is requested, with or without recursive selection
- **THEN** only the selected object tree is published through the existing strict selection sink
- **AND** an unknown or incomplete selection fails before any selected output file is published

#### Scenario: Unavailable or incomplete source

- **GIVEN** an inaccessible PostgreSQL source, a read failure or an unsupported extension target
- **WHEN** one of the three queries is requested
- **THEN** the command reports the failure or unsupported scope explicitly
- **AND** prior output and source rows remain unchanged, with no fallback to another backend
