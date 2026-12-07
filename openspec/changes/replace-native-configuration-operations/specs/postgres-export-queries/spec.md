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
row-level security; preflight admission SHALL reject known nonordinary objects
before locking, and only the named relations SHALL be locked. The census of
names and catalog identities SHALL be rechecked after locking, before reading
configuration rows; a different catalog shape or identity SHALL be refused.
Every payload row SHALL retain an exact non-null name, part, declared total
size and physical byte length. All parts of one name SHALL declare the same
total size, form a contiguous complete sequence and collectively contain
that number of bytes. The complete staged payload SHALL agree with the
previous staged-name census within the same held transaction. Each command
and result set SHALL have its exact completion receipt and row count, and
transaction ownership SHALL remain unchanged until acknowledged COMMIT.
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

#### Scenario: Empty versus incomplete selected metadata

- **GIVEN** a requested non-Configuration/non-Language object and a PostgreSQL
  configuration whose two physical tables have been proven empty
- **WHEN** the query attempts selection
- **THEN** it reports the unknown object without creating output
- **AND** a nonempty incomplete main storage view is not treated as an
  affirmative empty census

#### Scenario: Unavailable or incomplete source

- **GIVEN** an inaccessible PostgreSQL source, a read failure or an unsupported extension target
- **WHEN** one of the three queries is requested
- **THEN** the command reports the failure or unsupported scope explicitly
- **AND** prior output and source rows remain unchanged, with no fallback to another backend

#### Scenario: Incomplete physical part or staged census

- **GIVEN** a missing final part, NULL binary payload, inconsistent total or
  physical byte size, or a staged payload that differs from its held census
- **WHEN** any main configuration export query reads that generation
- **THEN** it refuses before returning inventory or selected object bytes
- **AND** previous output is unchanged even when the protocol row-count tag
  itself agrees with the delivered incomplete rows
