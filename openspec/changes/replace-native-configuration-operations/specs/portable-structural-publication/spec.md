## ADDED Requirements

### Requirement: Structural publication retains the complete shared typed decision

Backend-independent existing publication SHALL construct genuine complete S1
inputs from the bound source rows, schema, DBNames, derived service caches and
locked backend facts. It SHALL reuse the existing conservative admission,
S1 reason classification and independent-decoder agreement before retaining
the complete engine plan privately in PublicationPlan. SQL rendering SHALL
remain a backend operation. Production cache skip options SHALL be false.

#### Scenario: An admitted structural stage

- **GIVEN** an applied catalog/document configuration and a complete supported S1 stage
- **WHEN** source-bound structural facts and the shared decoders agree
- **THEN** the plan SHALL retain every object/table operation and cache rewrite
- **AND** DBNames, its version, cache header rules, DBSchema, main SchemaStorage, mobile state and configuration rows SHALL form one output
- **AND** an executor that does not consume structural operations SHALL refuse before mutation.

#### Scenario: Facts or admission cannot justify publication

- **GIVEN** missing/stale structural facts, actual registration/predefined/extension conflicts, an unexplained body change or decoder disagreement
- **WHEN** structural planning runs
- **THEN** it SHALL refuse without substituting an empty active state, fake SQL source or bootstrap plan
- **AND** complete source/physical bindings SHALL remain mandatory.

### Requirement: PostgreSQL publishes admitted empty-table structural changes atomically

PostgreSQL SHALL consume the complete typed structural plan under its complete
initial lock set. In this increment every old application table being rebuilt
or dropped SHALL contain zero actual records. It SHALL retain exact unrelated
records and reject any unrepresented physical shape before DDL. New and
rebuilt tables SHALL use typed native PostgreSQL DDL and lossless logical
index projection, without inheriting the MSSQL key-count bound.

#### Scenario: Empty catalog/document schema changes

- **GIVEN** genuine empty source tables and an admitted new attribute, string widening, removal, index or section/object operation
- **WHEN** own apply runs without native tools on either supported platform profile
- **THEN** physical definitions and all planned service/configuration rows SHALL publish together
- **AND** repeat SHALL be a checked no-op.

#### Scenario: Application data, failure or guarded recovery

- **GIVEN** an occupied affected source table, stale source/layout, a real late write failure or a rehearsal
- **WHEN** publication is attempted
- **THEN** no partial schema, configuration or service change SHALL survive
- **GIVEN** a committed structural publication and unchanged full postimages
- **WHEN** recovery runs
- **THEN** it SHALL restore the exact original empty-table definitions and source/service rows atomically
- **AND** new application data or changed physical/data postimages SHALL prevent destructive recovery.
