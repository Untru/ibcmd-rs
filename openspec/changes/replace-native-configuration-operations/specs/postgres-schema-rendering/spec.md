## ADDED Requirements

### Requirement: PostgreSQL schema statements retain logical field types

The schema model SHALL retain the distinction between logical booleans and
one-byte binary values before rendering statements for a database backend.
Rendering for SQL Server SHALL preserve its existing `binary(1)` representation.
PostgreSQL rendering SHALL use the native 1C storage types and names from the
typed schema model, including the `mchar` extension, boolean fields, integer
row versions, bytea storage and clustered-index preference.

#### Scenario: Schema-owned service tables match native creation

- **GIVEN** the synthetic empty-infobase `DBSchema` and native PostgreSQL DDL
  recorded under `docs/apply/evidence/native-create-8.3.27/`
- **WHEN** each schema-owned physical table is rendered for PostgreSQL
- **THEN** its columns, type modifiers, nullability, defaults, indexes and
  fixed-binary storage SHALL match the recorded native structures.

#### Scenario: A logical boolean and a binary discriminator stay distinct

- **GIVEN** fields of native schema kinds `L` and `B(1)`
- **WHEN** they are lowered to physical columns
- **THEN** PostgreSQL SHALL render `boolean` and `bytea`, respectively
- **AND** SQL Server SHALL continue rendering `binary(1)` for both.

#### Scenario: Invalid structure is rejected before rendering executable SQL

- **GIVEN** a physical table with duplicate names after backend case folding,
  an index referencing absent columns, an invalid type bound or an invalid
  identifier
- **WHEN** PostgreSQL DDL is requested
- **THEN** rendering SHALL fail without returning a partial mutation script.

#### Scenario: A bounded string modifier is too large for PostgreSQL

- **GIVEN** an `NChar` or `NVarChar` length that cannot be represented by a
  positive signed 32-bit integer modifier
- **WHEN** a table or a typed column value is rendered
- **THEN** rendering SHALL fail before returning executable SQL.

#### Scenario: A new-generation table receives its final name

- **GIVEN** a verified new-generation table and its separately declared indexes
- **WHEN** its publication statements are rendered
- **THEN** the table and declared indexes SHALL receive their final names
- **AND** its automatically named primary-key constraint SHALL retain the
  generation name, matching the native PostgreSQL apply.

#### Scenario: A publication name conflicts within the modeled generation

- **GIVEN** a generation whose final relation name conflicts with a retained
  primary-key index, an owned identity sequence or a relation that has not
  yet been renamed
- **WHEN** its publication statements are rendered
- **THEN** the renderer SHALL reject the entire publication before returning
  executable statements
- **AND** it SHALL allow reuse of a name vacated by an earlier rename in the
  same valid sequence. Unrelated catalog names remain a checked-executor
  precondition.

### Requirement: PostgreSQL migration defaults are typed values

Migration default expressions SHALL be produced from typed values and the
target column type. They SHALL NOT translate SQL Server literals. A row-version
default SHALL follow the native integer representation. Date defaults SHALL
use the backend's explicit year offset. Value-storage payloads SHALL be passed
as binary data rather than inferred from an empty byte string.

#### Scenario: Typed defaults preserve storage distinctions

- **GIVEN** an explicitly typed default for a boolean, numeric, date, text or
  binary column
- **WHEN** the default is rendered for PostgreSQL
- **THEN** the expression SHALL be validated for the target type and safely
  quoted without depending on SQL Server syntax.
