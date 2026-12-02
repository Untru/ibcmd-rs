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

### Requirement: PostgreSQL proves exact physical restoration before replacing empty tables

Before an affected original table is dropped, the executor SHALL prove that
its complete represented catalog shape can be recreated from the typed old
schema. Owner, ACL, storage options, column/index semantics and dependencies
SHALL be checked against typed DDL witnesses inside the held transaction.
Original storage flags and generated constraint/index names SHALL be retained
as exact physical facts. Catalog SQL text SHALL never be used as an executable
replacement for typed rendering.

Persistent row/automatic-array type names and namespaces SHALL be captured in
the physical preimage and postimage. A generated-name witness SHALL normalize
only identities proven to match the backend's unconflicted naming rule and
the physical table's namespace. A collision-displaced identity that cannot be
restored exactly SHALL refuse before replacing the source table.

#### Scenario: Extra physical behavior or occupied source

- **GIVEN** actual records or a physical property not represented by the typed restoration model
- **WHEN** the executor prepares the replacement
- **THEN** it SHALL refuse without committing any table/configuration/service mutation.

#### Scenario: Exact typed structural recovery

- **GIVEN** a sealed structural postimage and unchanged empty affected tables
- **WHEN** recovery verifies all source and output bindings
- **THEN** typed old definitions, original storage flags and exact constraint/index names SHALL be restored with original configuration/service rows in one transaction
- **AND** any added application record or changed catalog postimage SHALL prevent destructive restoration.

#### Scenario: Automatic array identity displaced through supported type DDL

- **GIVEN** an automatic array type persistently renamed by a supported CREATE TYPE collision
- **WHEN** own apply prepares an empty-table replacement
- **THEN** it SHALL refuse before replacing the original table and preserve the exact type names/namespaces and source
- **GIVEN** the same persistent identity drift after a committed publication
- **WHEN** recovery checks the physical postimage
- **THEN** it SHALL refuse before destructive restoration and preserve the later identity.

### Requirement: PostgreSQL recovery has an explicit own command

The own `postgres-config-recover` command SHALL resolve the PostgreSQL target
through the existing connection/settings and password-source contracts, then
invoke only the public guarded recovery adapter on the supplied immutable
artifact directory. It SHALL never run a native command or reinterpret the
native `config repair` operation. Credentials SHALL not enter the report.

#### Scenario: Guarded recovery through the command line

- **GIVEN** a committed own publication and its complete unchanged recovery artifact
- **WHEN** `postgres-config-recover` runs against the bound PostgreSQL database without native tools
- **THEN** the adapter SHALL restore the exact original source and physical state atomically
- **AND** wrong targets, corrupt artifacts, application/catalog drift and interrupted writes SHALL fail without a partial restoration.

### Requirement: Catalog-mutating PostgreSQL publication uses a protected fresh snapshot

Any planned application table/type CREATE, DROP, rebuild or rename, and any
recovery that drops/recreates tables, SHALL protect the persistent definition
catalogs underlying its physical facts. Sorted public locks SHALL precede
catalog SHARE locks, and all such locks SHALL precede the first SELECT of
the final serializable snapshot. A preliminary read-only plan MAY be rolled
back, but SHALL write no artifact, seal, DDL or service state. The final
snapshot SHALL reread and bind the complete inventory, source and physical
context to that preview. A late catalog lock SHALL never reuse an older
snapshot.

The caller SHALL possess PostgreSQL's ordinary privileges required for these
LOCK modes. Missing capability SHALL produce an explicit error before any
mutation; no role or GRANT changes and no unsafe opt-out SHALL occur. First
publication without physical DDL, module-only publication and no-op SHALL
not acquire these stronger catalog locks.

#### Scenario: Real concurrent persistent metadata changes

- **GIVEN** another session attempts supported type-name, ACL, comment or index-definition DDL
- **WHEN** a protected catalog-mutating publication/recovery executes
- **THEN** the conflicting DDL SHALL block/fail or the own transaction SHALL roll back without discarding either source
- **AND** all retained/created raw row/array type identities and unrelated definitions/data SHALL remain bound.

#### Scenario: A planned rowtype name is already occupied

- **GIVEN** a generation/final row or array type name belongs to an unrelated persistent type
- **WHEN** the protected plan reserves its type identities
- **THEN** it SHALL refuse before CREATE can displace the unrelated automatic array
- **AND** preserved definitions SHALL also verify raw type identities before commit.

### Requirement: PostgreSQL index-owned types are part of physical publication

All index-owned composite and automatic array types SHALL be read through one
catalog adapter, including explicit missing/malformed linkage detection.
Destructive empty-table publication and recovery SHALL bind their exact names,
namespaces, OIDs/linkages, owner/ACL, comments, labels and remaining catalog
properties. A typed recreation witness MAY normalize only verified own OIDs
and canonical generated names; it SHALL retain every other property. An
unrepresented displaced name or annotation SHALL refuse before the original
is dropped. New final/generation index row and array names SHALL be reserved
under the complete initial catalog locks before CREATE can rename an
unrelated automatic array.

#### Scenario: An index type contains an unrepresented source property

- **GIVEN** an index row/array annotation, ACL or noncanonical automatic-array identity
- **WHEN** empty structural publication proves typed recreation
- **THEN** it SHALL preserve that property exactly or refuse before replacing the original table
- **AND** the complete source and persistent catalog state SHALL remain unchanged after refusal.

#### Scenario: An index type changes after publication

- **GIVEN** a sealed structural postimage and a later change to an index-owned type
- **WHEN** recovery verifies the physical postimage
- **THEN** the change SHALL prevent destructive recovery and all current data/definitions SHALL remain unchanged.

### Requirement: Every PostgreSQL recovery DROP target has a complete catalog proof

First-publication and structural recovery SHALL retain the same complete raw
catalog facts used by the existing typed shape reader. Names, namespaces,
table/column/index properties, comments, labels, owner/ACL and replication
identity SHALL remain bound alongside index-owned types and persistent index
extension dependencies. Catalog fields introduced by a newer PostgreSQL
server SHALL retain their actual values when present and represent absence
without requiring those fields on older servers. All destructive
targets and empty originals to recreate SHALL have complete proofs before
any recovery write, including disposable witness DDL. Exact current-state
comparisons SHALL never replace a present proof with legacy compatibility.

#### Scenario: First-created metadata changes before recovery

- **GIVEN** a first publication and a later table, column or index comment or replication-identity change
- **WHEN** recovery checks its current catalog postimage
- **THEN** recovery SHALL refuse before destructive writes and preserve the full current source and catalog state.

#### Scenario: An index has an automatic extension dependency

- **GIVEN** a source index with an explicit extension dependency, or such a dependency added after publication
- **WHEN** destructive structural publication or recovery verifies the relational catalog
- **THEN** the relationship SHALL be preserved exactly or the operation SHALL refuse before replacing or dropping the index
- **AND** every source row, definition and existing dependency SHALL remain unchanged after refusal.

#### Scenario: A legacy artifact lacks complete catalog facts

- **GIVEN** an artifact from an earlier producer without the new proof fields
- **WHEN** recovery would DROP or recreate a table
- **THEN** missing proof SHALL cause refusal before any write
- **AND** body-only recovery MAY compare legacy facts only for objects it leaves physically untouched, preserving the producer's serialization/hash and current untouched metadata without a public bypass flag.
