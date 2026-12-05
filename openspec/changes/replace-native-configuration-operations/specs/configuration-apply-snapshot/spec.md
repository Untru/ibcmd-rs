## ADDED Requirements

### Requirement: Existing-publication plans reuse shared admission

The existing-configuration planner SHALL run the shared apply-check Inputs and
RowProvider rules over complete validated logical rows. It SHALL bind actual
backend context, preserve staged row headers, include required service/data/schema
transitions and return one immutable output. It SHALL NOT substitute first-load
bootstrap for an existing configuration or manufacture a SQL client.

#### Scenario: An existing common module changes its code

- **WHEN** a complete stage changes a common module body and source context proves no pending registration work
- **THEN** the shared rules account for the change without restructuring
- **AND** one publication promotes the staged rows and advances mobile version state
- **AND** application and extension state retain their bound source identity

#### Scenario: Required backend context is unavailable

- **WHEN** planning requires application, registration or extension facts not bound to its source
- **THEN** planning fails before returning a publishable output
- **AND** no executor interprets missing context as empty tables or absent extensions

#### Scenario: A saved context is attached to another physical preimage

- **WHEN** application state changes while the configuration fingerprint remains equal
- **THEN** the public executor rejects a plan carrying the old backend binding
- **AND** the source file and previous recovery copy remain unchanged

#### Scenario: A copy-ready module body has invalid framing

- **WHEN** a staged body is classified by the shared typed Module codec but its complete payload is malformed
- **THEN** planning rejects the body before publication
- **AND** bootstrap and existing publication apply the same payload-framing rule

### Requirement: Typed existing-record migration

The existing-configuration planner SHALL describe every copied or defaulted
application column with a typed source or native default, including nullable
folder predicates and logical field roles. File and PostgreSQL executors SHALL
consume those values without parsing SQL. The compatibility MSSQL expressions
SHALL be rendered from the same typed description and preserve measured output.

#### Scenario: A hierarchical catalog receives an attribute

- **WHEN** planning adds an item-only nullable attribute to an existing catalog
- **THEN** its default has an explicit item predicate and native scalar value
- **AND** unrelated columns retain their named physical source table and column
- **AND** the existing MSSQL expression and refusal behavior remain unchanged

#### Scenario: A column needs an unmeasured conversion

- **WHEN** an existing field changes type outside the supported migration rules
- **THEN** planning fails before returning a publishable transition
- **AND** no backend substitutes a guessed conversion or native executable

### Requirement: Shared first-publication plan

The first-application planner SHALL derive one backend-independent output
snapshot from the validated stage and the measured bootstrap generator.
It SHALL bind its input fingerprint, preserve staged payloads and attributes,
consume ConfigSave, and include service and schema changes together.
Executors SHALL check that preimage before writing and the complete planned
postconditions before publication. A backend-specific timestamp SHALL be
provided explicitly; a timestamp from another backend SHALL be refused.

#### Scenario: A first stage needs no application tables

- **WHEN** a valid first stage contains languages and common modules
- **THEN** the plan contains Config, derived SI and mobile version state
- **AND** unrelated source rows and the input snapshot remain unchanged
- **AND** there is no fabricated old configuration generation

#### Scenario: A derived cache spans native storage parts

- **WHEN** a logical service payload exceeds one native storage part
- **THEN** the plan splits it into contiguous parts carrying the total size
- **AND** it imposes no limit on the logical payload size or part count

#### Scenario: Bootstrap cannot account for a metadata family

- **WHEN** the bootstrap generator cannot build the family's schema or caches
- **THEN** planning fails before returning a publishable output
- **AND** no executor substitutes a promotion-only result or native fallback

### Requirement: Explicit initial configuration state

The shared apply snapshot SHALL distinguish an empty active configuration
from an applied configuration. Missing or malformed `versions` in a
nonempty active configuration SHALL be rejected; the planner SHALL NOT
invent an active generation. First application SHALL require complete
staged root, version and versions rows and the corresponding descriptor.
Recognizing this state alone SHALL NOT authorize publishing an apply
without its schema and service bootstrap.

#### Scenario: Own-created base has no active generation

- **WHEN** Config is empty and ConfigSave contains a complete first stage
- **THEN** the snapshot identifies first application without an old generation
- **AND** the executor must bootstrap schema and service state before publication

#### Scenario: Existing configuration loses its versions row

- **WHEN** Config has other rows but no complete versions row
- **THEN** snapshot validation fails before any mutation

### Requirement: Bind every physical input

The snapshot SHALL preserve and fingerprint every physical row's name,
part number, timestamps, attributes, declared size and bytes. Timestamp
representations SHALL be tagged by backend. Duplicate row keys,
inconsistent or incomplete part sets, reused active generations and
unfinished schema generations SHALL be rejected before publication.

#### Scenario: A header changes without a content change

- **WHEN** a source row's timestamp, attributes, size or part changes
- **THEN** its snapshot identity changes even if its binary content is identical

#### Scenario: Interrupted restructuring remains pending

- **WHEN** SchemaStorage is not idle or differs from the published main schema
- **THEN** first-application classification does not admit the unfinished state

### Requirement: File preimages retain their publication descriptor

The File snapshot reader SHALL use the same descriptor and write lock for
configuration rows, service records and physical table descriptions. It SHALL
select schema fields by validated names and native types, preserve File
timestamp bytes and return a complete file/filesystem identity. Snapshot-bound
publication SHALL recheck that identity before work and after the final caller
check, without reopening the source or weakening existing recovery, identity
or permission gates.

#### Scenario: A File schema description changes field order

- **WHEN** supported service columns are described in a different order
- **THEN** the snapshot reads their values by name and validated native types
- **AND** duplicate columns or values of an incompatible type are rejected

#### Scenario: The physical source changes at the final check

- **GIVEN** a completed private generation and an earlier File source identity
- **WHEN** the held source descriptor no longer hashes to that identity
- **THEN** publication is refused and the previous backup remains untouched
- **AND** no partial private generation is published

### Requirement: Validate stored body framing before publication

An existing-configuration body transition SHALL validate each changed body's
complete compressed framing and its classified payload format. A metadata
classification that a body does not restructure tables SHALL NOT substitute
for this validation. Unsupported payload admission SHALL remain an explicit
unfinished transition rather than publishing unchecked bytes.

#### Scenario: A managed-form body is corrupt

- **WHEN** a staged form body has malformed compression, invalid text or an incomplete form envelope
- **THEN** apply refuses it before changing the database or its earlier backup
- **AND** a valid complete bundle with an edited module remains publishable byte for byte

#### Scenario: Plain module text has an incomplete compression stream

- **WHEN** a readable BOM-prefixed module lacks its final DEFLATE block or has trailing compressed bytes
- **THEN** both first and subsequent publication reject the body
- **AND** readable text from a tolerant exporter decoder does not bypass this check

#### Scenario: A complete stage repeats an unchanged known body

- **GIVEN** the metadata checker resolved its existing copy-only role
- **WHEN** every stored part, attribute, declared size and payload matches the active preimage
- **THEN** a code update preserves the body without requiring a new codec interpretation
- **AND** a changed opaque payload or attributes still require implemented typed admission
