## ADDED Requirements

### Requirement: Bookkeep the verified empty extension-store collection

When a first main configuration creates physical relations or seeds existing
core records, the own executor SHALL publish the native empty CAS collection
and extension cached-properties markers in Files. It SHALL first establish
empty ConfigCAS/ConfigCASSave and extension registry/restructure preimages
under its backend publication custody. The marker payload clocks SHALL use
the logical local calendar while physical row timestamps use the backend's
calendar, including the verified SQL Server year offset. The markers SHALL
participate in the same atomic publication and exact recovery preimages.
No extension content or opaque platform identities are copied or fabricated.

#### Scenario: Physical first publication into an empty extension store

- **GIVEN** all represented extension CAS, registry and restructure state is empty
- **WHEN** first publication creates application relations or seeds an existing core relation
- **THEN** the two marker rows match the native wire calendar and both carry the bound publication timestamps
- **AND** repeat application does not rewrite them

#### Scenario: Descriptor-only first publication

- **WHEN** no relation is created and no existing core record is seeded
- **THEN** no empty CAS collection marker is generated

### Requirement: External-source first-publication Files registry

The shared first-configuration plan SHALL derive every external-source
owner from the validated root collection and generate its native empty
state and the ordered owner vector with the staged configuration generation.
No external data-source connection is opened. The backend SHALL publish the
rows atomically with configuration and schema and include them in recovery.
Unknown wire-width or existing incompatible registry state SHALL be refused
before publication instead of manufacturing a partial registry.

#### Scenario: First publication with external sources

- **GIVEN** a validated first configuration with one or more external-source owners
- **WHEN** the platform-independent first-configuration plan is built
- **THEN** each owner has exactly one empty-state Files record and the vector contains exactly those canonical UUIDs and the configuration generation
- **AND** the same typed records are consumed by File, PostgreSQL and MSSQL publication

#### Scenario: No external-source metadata

- **WHEN** the root contains no external-source owners
- **THEN** the first planner does not create any external-source registry rows

### Requirement: File first apply publishes through the own CLI

The File `infobase config apply` route SHALL read its source under the File
writer lock, consume the shared typed first-application plan and publish the
configuration, empty stage, service rows, schema state and created table
definitions in one snapshot-bound generation. It SHALL use no installed
platform executable. An empty stage SHALL return success without mutation.

#### Scenario: Create, import, apply, export and repeat without the platform

- **GIVEN** an own-created File base and a supported clean-room configuration
- **WHEN** the CLI imports and applies it with native discovery unavailable
- **THEN** the active configuration and generated service state verify
- **AND** export reproduces the configuration and a repeat apply changes no bytes

#### Scenario: Planning cannot account for a staged family

- **WHEN** the shared planner cannot generate all required schema and service state
- **THEN** File apply refuses before publication and preserves the previous backup

#### Scenario: First File publication has unresolved extension storage

- **WHEN** an uninitialized main configuration coexists with CAS payloads, extension registry records or non-main schema state
- **THEN** the locked File executor refuses publication even when called with an already constructed public plan
- **AND** it reads actual records under validated native field descriptions
- **AND** it preserves the complete file and the previous recovery copy

### Requirement: Exact MSSQL first-publication profile

The SQL-only apply SHALL admit the evidenced exact 8.5.1.1529 storage profile
for first publication, a subsequent empty-stage no-op and the independently
evidenced exact-build existing-publication scopes (including the ordinary
registry-leaf scope), after verifying the live layout and identity
fingerprints. It SHALL NOT treat that build as 8.5.1.1150 or enable unmeasured
activation, dynamic apply, extension writes or other unmeasured nonempty
incremental publication.

#### Scenario: First publication and repeat on the exact build

- **GIVEN** an empty own-created MSSQL infobase and a supported complete stage on 8.5.1.1529
- **WHEN** its declared storage fingerprints and the portable first-publication plan verify
- **THEN** apply uses the evidenced 8.5 schema plan without native discovery
- **AND** an empty-stage repeat returns success without publication

#### Scenario: An unmeasured subsequent update

- **GIVEN** a nonempty active configuration and nonempty stage on 8.5.1.1529
- **WHEN** exclusive apply is requested for a transition outside the separately evidenced exact-build existing-publication scopes
- **THEN** it refuses before writing an incremental plan

#### Scenario: Existing plain Catalog on the exact build

- **GIVEN** a nonempty active configuration on 8.5.1.1529 with a measured existing plain Catalog ledger and a stage changing Catalog Comment or adding unindexed own variable-string attributes
- **WHEN** the complete raw staged inventory, typed metadata comparison and required physical allocation facts verify
- **THEN** the independent SQL Server apply publishes the measured changes without invoking native ibcmd
- **AND** the new field reuses the lowest verified available name within the existing ledger before extending it
- **AND** actual application rows, generated service state and schema match the typed plan, with a native-empty default for new fields and no mutation on an empty-stage repeat

### Requirement: Generate first-configuration service state

First application SHALL produce a backend-independent plan containing the
configuration's schema and required service information. It SHALL represent
an empty active configuration explicitly, without an invented previous
generation. The executor SHALL publish configuration, schema and service
changes as one verified operation without invoking native ibcmd.

#### Scenario: Measured descriptor-only registry families

- **GIVEN** the complete admitted initial stage contains measured descriptor-only DocumentNumerator, EventSubscription, FunctionalOptionsParameter, HTTPService, Interface, SessionParameter, StyleItem, WebService, WebSocketClient, XDTOPackage or supported PaletteColor roots
- **WHEN** the planner validates the complete native descriptor envelope, owner, typed references, registry identities and absence of unmeasured owned children and assets
- **THEN** it SHALL add their exact registry records in measured root order and class lifecycle without generating spurious DBNames/schema or other service changes
- **AND** unresolved dependencies, malformed descriptors, competing identities or unrepresented body/child variants SHALL fail closed before any backend writes.

#### Scenario: Initial language and common module

- **GIVEN** an empty active configuration and a complete admitted stage with a language and a common module
- **WHEN** the first-configuration plan is built
- **THEN** it creates the sixteen native service-information rows and a version entry for each
- **AND** it initializes MobileVersions.dat with the planned generation
- **AND** both platform profiles reproduce the independently measured cache semantics

#### Scenario: Initial Bot queues

- **GIVEN** an admitted first stage contains Bot descriptors with either predefined flag value and a represented picture reference
- **WHEN** the planner validates the descriptors in the closed metadata graph
- **THEN** it SHALL allocate one incoming-message queue per descriptor in native order, with its two unique indexes
- **AND** the queue and the existing system Bots table SHALL remain empty on first publication
- **AND** the registry and all schema/service rows SHALL match the native reference, including composed reference owners, enumeration, exchange plan and constant allocations
- **AND** an unrepresented auxiliary asset SHALL be refused before publication.

#### Scenario: Initial bodyless common forms and presentations

- **GIVEN** a first stage contains a CommonForm whose declared type is Ordinary or Managed and no form body row exists
- **WHEN** the complete descriptor is validated in the closed metadata graph
- **THEN** it SHALL be retained exactly and its registry, declared form-type property and localized extended presentation and explanation SHALL be generated as in native first publication
- **AND** the absence of a body SHALL not cause an invented bundle or rejection of a valid descriptor
- **AND** the form body validation for a present managed body SHALL remain strict; an unrepresented present ordinary body SHALL fail before publication until its physical contract is implemented.

#### Scenario: Present native sparse empty managed form

- **GIVEN** an admitted managed form with an empty root, an empty Attributes container or the canonical unnamed root AutoCommandBar followed by that container, no module and no item assets
- **WHEN** its source is compiled for either measured stored layout
- **THEN** the compiler SHALL reproduce the complete native sparse body with no artificial root command bar
- **AND** the reader SHALL emit the canonical unnamed default root AutoCommandBar and empty Attributes container when the measured root owns no stored bar
- **AND** strict staged verification SHALL require that canonical export and the same XML edition rather than accepting arbitrary missing form properties.

#### Scenario: Initial Sequence recorder and boundary relations

- **GIVEN** the first stage contains Sequence declarations bound to a nonempty list of declared documents and represented dimensions
- **WHEN** the complete descriptor graph and references have been validated
- **THEN** the plan SHALL allocate each sequence's main and boundary relations, dimensions and represented shared-field indexes in native order
- **AND** its registry, generated-type index, record-set type group, table names, document relationship cache and XDTO types SHALL reproduce the measured native outputs
- **AND** no runtime sequence or boundary records SHALL be invented
- **AND** document mappings SHALL bind to a declared recorder attribute of the matching expanded type, mandatory physical key fields SHALL be indexable, and a declared record-set module SHALL have a complete valid inventory and payload
- **AND** unknown references, empty document lists and unrepresented mapping/physical effects SHALL fail before publication.

#### Scenario: Initial DocumentJournal registration and physical columns

- **GIVEN** the first stage contains a document journal with a nonempty ordered RegisteredDocuments list and declared columns
- **WHEN** its complete descriptor graph binds the documents and column references to physical owners
- **THEN** the plan SHALL allocate an initially empty journal relation with the matching document and numbering type, column fields and native index definitions
- **AND** registry, generated types, column type patterns, localized presentation and shared document relationship caches SHALL reproduce the measured native outputs
- **AND** unsupported owned effects, empty document or column references and invalid physical index keys SHALL fail before changes are written.

#### Scenario: Initial DocumentJournal shared and composed columns

- **GIVEN** a journal with declared columns and applicable common attributes
- **WHEN** columns map to multiple registered documents with measured finite string, numeric or date qualifier combinations
- **THEN** the column type cache and physical storage SHALL use the merged qualifier domains, and the storage fields SHALL be nullable when a registered document lacks a column mapping or common attribute
- **AND** common field and index identities SHALL be reused or allocated in native order, their additional-order indexes SHALL include only the own additional-order columns, and each own additional-order index SHALL include the other own additional-order columns
- **AND** unrepresented type unions and invalid physical key types SHALL fail before publication.

#### Scenario: Initial nonpersistent reports and processors

- **GIVEN** first publication contains Report and DataProcessor descriptors with measured generated types, inline members and declared owned managed forms or modules
- **WHEN** their complete descriptor and asset graph is validated
- **THEN** registry member traversal, generated Object/Manager and tabular-section type groups, localized presentations and native property cache SHALL follow measured native order
- **AND** no application tables or reference types SHALL be invented for nonpersistent objects
- **AND** native managed-form reference roles, presentation-bearing form wrappers, declared composition templates and direct member/ancestor type dependencies SHALL preserve complete owner identity and measured order
- **AND** unbound generated identities, owned descriptors, invalid module payloads and unrepresented owned effects SHALL fail before publication.

#### Scenario: Initial catalogs and documents

- **GIVEN** a complete staged configuration containing admitted Catalog and Document objects
- **WHEN** initial schema and caches are generated
- **THEN** all objects of each family are traversed together, without an incremental one-object-per-kind limit
- **AND** physical tables, DBNames and all affected service rows are generated using the shared models
- **AND** initial maps use their complete measured insertion history and do not require a fabricated old neighbour
- **AND** either supported profile reproduces its independently measured native schema and cache results

#### Scenario: Initial object members and tabular sections

- **GIVEN** a complete admitted Catalog/Document configuration with own attributes, tabular sections and section attributes
- **WHEN** first-application schema and service state are generated
- **THEN** the shared create models generate every main/section table field, key and DBNames binding from checked metadata types
- **AND** registry records traverse each root object and its members in native preorder, allocating a class binding on its first use
- **AND** type, help, synonym and XDTO caches include the same nested members and supported object references
- **AND** full DBNames, schema and all sixteen SI bodies are compared against retained authentic native references where available
- **AND** both selected profiles have permanent positive/negative tests without claiming an unmeasured native profile result
- **AND** unknown member patterns and unimplemented predefined/help/template assets fail before publication and remain open acceptance work

#### Scenario: Physical metadata needs additional generation

- **WHEN** a staged family needs physical tables or nonempty service-cache structures
- **THEN** its schema and service changes must be generated before publication
- **AND** an unimplemented family fails before any writes and remains incomplete acceptance work
- **AND** the executor cannot substitute configuration-row promotion for those changes

#### Scenario: Initial common pictures and scalar templates coexist with forms

- **GIVEN** a generated configuration mixing admitted languages, modules, common forms, physical owners and their managed forms with CommonPicture and TextDocument/BinaryData CommonTemplate objects
- **WHEN** the first-configuration plan is built on either selected platform
- **THEN** schema-owned descriptor facts validate identities, headers, flags and template types before service generation
- **AND** each declared resource body is bound to its unique owner through the existing asset or template-body owner
- **AND** the plan generates every required registry, schema, DBNames, FILES and derived cache change in the same publication
- **AND** registry class first-use and root/member preorder remain correct when resource UUID order differs from traversal order
- **AND** all sixteen SI bodies and complete resource payloads are compared against independently measured native mixed configurations

#### Scenario: Resource payloads have complete framing and evidenced absence

- **WHEN** an initial resource descriptor or body has malformed framing, an unsupported layout, an invalid identity, a mismatched type or an unclassified reference
- **THEN** planning fails before any publication
- **AND** missing, orphan, unlisted and case-aliased body identities cannot silently change resource ownership
- **AND** legal empty or absent bodies follow the measured descriptor/body inventory contract rather than a blanket mandatory-body rule
- **AND** scalar body decoding reuses the existing shared text/binary codec and preserves arbitrary body bytes without forced UTF8 conversion
- **AND** unimplemented template kinds and resource variants remain explicit incomplete acceptance work rather than successful row promotion

#### Scenario: Initial declared common attributes and first-use allocation

- **GIVEN** a complete initial configuration with a known CommonAttribute descriptor and applicable Catalog and Document owners
- **WHEN** the initial planner verifies the closed inventory and creates physical entries
- **THEN** unused descriptors contribute only registry records
- **AND** fields and shared indexes are allocated in the measured native owner traversal order rather than once per applying table
- **AND** applicable physical entries and XDTO properties use the declared type and use-map
- **AND** an indexed key is representable by its lowered physical columns; XDTO property and reference-type names follow the native XML NCName domain with escaped XML attribute serialization
- **AND** unknown use-map effects or unsupported service consequences fail before publication
- **AND** incremental creation guards are not relaxed

#### Scenario: Initial template descriptors and non-scalar body envelopes

- **GIVEN** a configuration with declared CommonTemplate descriptors of the known kinds, with absent bodies or retained native SpreadsheetDocument, DataCompositionSchema and AddIn bodies
- **WHEN** the initial plan is built on either selected platform
- **THEN** absent bodies are valid and all declared template types are checked against the shared vocabulary
- **AND** populated spreadsheets use the strict native MOXCEL framing reader and populated schemas use the native document boundaries and XML role analyzer with declared StyleItem references
- **AND** populated AddIn templates are validated by the existing exact binary envelope
- **AND** the promoted payload bytes and all non-registry service rows match the measured native controls
- **AND** malformed frames, unbound owners, undeclared suffixes and other unimplemented populated template kinds refuse the entire plan without publication

#### Scenario: Initial owned managed Catalog and Document forms

- **GIVEN** an admitted Catalog or Document with declared managed Form descriptors and complete form bundles
- **WHEN** the first-configuration plan is built
- **THEN** schema-owned owner collections bind every unique child identity before resolving owner form references
- **AND** each descriptor identity, supported owner wrapper, source asset binding and complete form/module framing is validated
- **AND** registry parent/class/preorder and required form service entries are generated in the same publication plan
- **AND** original descriptor and bundle payloads remain byte-identical
- **AND** undeclared, shared, missing, corrupt or ordinary-form children fail before any publication
- **AND** all sixteen SI bodies, complete DBNames and metadata entries are compared with retained native references where available

#### Scenario: Initial exchange plans have complete Node and registration state

- **GIVEN** a declared ExchangePlan with a valid ThisNode identity and a complete descriptor and content graph
- **WHEN** an initial application is planned and executed independently of the platform
- **THEN** the measured Node table and any content-selected registration relations are allocated in native traversal order
- **AND** native reference/object types and all service caches are generated
- **AND** a new current-node record with the descriptor-bound predefined identity, operation values and backend-correct row-version semantics is initialized atomically on each supported backend
- **AND** failed or unrepresented descriptor/content/seed coordinates refuse publication without skipping metadata or records

#### Scenario: Scheduled jobs allocate native relations and predefined instances

- **GIVEN** a base configuration with complete measured ScheduledJob descriptors and resolvable method owners
- **WHEN** the initial apply plan is generated on File, PostgreSQL or SQL Server
- **THEN** each declared job receives its measured physical table in native allocation order and registry ownership
- **AND** an ordinary job starts empty, while a predefined job receives one publication-bound instance with exact descriptor values and a newly encoded default activation schedule
- **AND** no uninitialized oracle padding or generated native identity is copied
- **AND** recovery verifies the exact generated postimage before writing, and an unrepresented descriptor or schedule layout is rejected before publication

#### Scenario: Initial constants and functional options are physically and logically bound

- **GIVEN** complete admitted Constant descriptors and FunctionalOption content referencing declared metadata
- **WHEN** the first publication is planned
- **THEN** native typed singleton tables and records, names, generated type caches and presentation entries are allocated in measured order
- **AND** declared DefinedType uses resolve for storage and XDTO and publish the exact direct, inverse and global type-usage properties
- **AND** generated XDTO names are validated in their emitted qualified form
- **AND** functional-option locations resolve to a published boolean store and measured visible registry classes generate the inverse service cache without deleting invisible references from the descriptor
- **AND** an unrepresented store, malformed descriptor or unidentified target fails before any write
- **AND** execution and recovery verify the exact singleton record and owned metadata state across the three supported backends

#### Scenario: First publication of accumulation register movements and totals

- **GIVEN** the complete stage declares accumulation registers with measured balance or turnover relations and registered recorder documents
- **WHEN** the planner binds the generated identities, fields and recorder ownership graph
- **THEN** it SHALL produce the native movement, totals or aggregation relations, their field/index definitions, names, generated type cache, recorder map and XDTO record graph
- **AND** option table identities SHALL follow the separate native allocation phase, and the splitting option seed SHALL use the measured backend storage contract
- **AND** a splitting register with an ordinary own or applicable common-attribute index SHALL be refused until its schema and option-row consequences are independently measured
- **AND** an index on a common attribute excluded from that splitting register SHALL NOT by itself trigger the refusal
- **AND** invalid recorder bindings, unindexable mandatory keys and unrepresented schema or owned asset effects SHALL fail before publication.

#### Scenario: First publication of coupled business processes and tasks

- **GIVEN** complete measured BusinessProcess and Task descriptors with their declared task/route-point graph
- **WHEN** the first publication plans complete metadata, physical relations and owned staged assets
- **THEN** it SHALL generate the native process, route-point and task relations in measured order, retaining typed inverse Process/Point references and addressing indexes
- **AND** the route-point rows SHALL be generated from verified raw item identities and declared orders, not copied from an oracle
- **AND** the registry, NamesTables, family type sets, inverse Task properties and XDTO types SHALL represent the same declared graph
- **AND** unbound or unsupported reference layouts, malformed flowchart item framing or unrepresented owned assets SHALL fail before publication.

#### Scenario: First publication of independent and recorder-subordinate information registers

- **GIVEN** the verified stage declares information registers, their dimension, resource, attribute and command metadata, and any required recorder documents
- **WHEN** the first publication builds the backend-neutral schema and service state
- **THEN** the native InfoRg and measured periodic totals relations, fields, indexes and DBNames are generated in the exact native allocation order
- **AND** the complete registry, type, presentation, XDTO and direct/inverse type-usage properties explain all declared members
- **AND** the functional-option boolean register-resource location is bound to the actual published field
- **AND** the resulting relations are initially empty and all unrepresented layouts are refused before mutation

#### Scenario: Initial empty external-data-source roots are metadata only

- **GIVEN** complete admitted ExternalDataSource root descriptors with no Cube, Table, Function or owned external asset
- **WHEN** the first publication derives registry and generated-type services
- **THEN** each owner receives the measured registry identity and its three Manager, TablesManager and CubesManager TypeIndex slots in native order
- **AND** the closed graph validates every type and value identity without aliasing another metadata owner, generated identity or reserved type set
- **AND** one measured global empty ExtDataSrcPrms relation is allocated in native order, with typed fields and index, independently of the number of source roots
- **AND** the planner does not fabricate application tables, TypeSets members, XDTO objects or populated connection parameters, and no external connection is attempted
- **AND** a nonempty or malformed external-data-source descriptor or unrepresented body is refused before mutation

#### Scenario: Initial ExchangePlan generated records and recovery preserve typed defaults

- **GIVEN** a measured Node table with ordinary own or applying common attributes, fixed or variable strings, references and composite types, and an optional tabular section
- **WHEN** the first configuration is published
- **THEN** the current-node row contains every physical field with its measured native initial value and the tabular section remains empty
- **AND** File, PostgreSQL and SQL Server use their measured clock and row-version representations, including the SQL Server database year offset
- **WHEN** recovery is requested for the published generation
- **THEN** PostgreSQL replans the bound generation and clock, and SQL Server compares the transaction-captured server rowversion
- **AND** changes to generated rows or the recovery proof refuse mutation, even a no-op SQL Server UPDATE that changes only its rowversion

#### Scenario: Malformed configuration service row

- **WHEN** version or versions is malformed, compressed framing is incomplete, counts or UUIDs are invalid, or the version conflicts with the descriptor or selected platform
- **THEN** the initial plan fails before schema or service publication
- **AND** unknown feature IDs and unclassified inventory entries cannot be published
- **AND** absent optional module bodies remain admissible when their ordinary initial inventory is consistent

#### Scenario: Complete archived CF map with measured count deficit

- **WHEN** a CF archive declares two fewer version pairs than its complete serialized list, counting the generation, and the unique listed names exactly cover every archived non-service row with all three embedded configuration service rows present but unlisted
- **THEN** the common live load boundary retains every non-versions payload, retains the counted archive versions, gives the two uncounted trailing rows and `root`/`version` zero versions, and writes a fresh `versions` row identity with the complete count
- **AND** the ordinary database versions parser continues to reject malformed counts without repair
- **AND** malformed pairs, unbound archive inventory and other inconsistent archive counts fail before staging

#### Scenario: Correctly counted complete archived CF map

- **WHEN** a correctly counted CF version map uniquely covers every archived non-service row and the embedded service rows are present in the physical inventory
- **THEN** live load preserves all counted versions except a fresh `versions` row identity, supplies zero versions for absent `root` and `version` entries, and publishes the complete count
- **AND** File, PostgreSQL and MSSQL use the same archive conversion while retaining every other packed row byte-for-byte

#### Scenario: Invalid physical descriptor projection

- **WHEN** a declared physical descriptor has an unknown owner tag, a stored UUID mismatch or no complete physical plan
- **THEN** metadata-model admission rejects it before publication
- **AND** positional slot projections alone cannot authorize it
- **AND** declared Catalog and Document object/manager modules use existing asset routes and preserve their payloads

#### Scenario: Initial managed common form

- **GIVEN** an admitted CommonForm descriptor and its declared complete managed-form bundle
- **WHEN** initial service state is generated
- **THEN** registry flags come from checked logical properties and the form-type property comes from the shared descriptor schema
- **AND** the native Windows reference reproduces all sixteen SI bodies exactly
- **AND** the bundle remains byte-preserved
- **AND** both the source writer's seven-field envelope and the native ten-field envelope are admitted through named roles and existing typed root/section readers
- **AND** a missing bundle, unknown or incomplete envelope/root, invalid section count, unsupported footer or trailing bytes is rejected before publication
- **AND** ordinary forms and additional unimplemented service properties remain explicit incomplete work

#### Scenario: A valid root footer follows a missing required prefix

- **WHEN** a managed-form body retains a valid root footer but omits or corrupts required header members or counted-prefix sections
- **THEN** complete form admission and the bootstrap planner reject it before publication
- **AND** the child-count position is derived from the shared typed header, property-pair count and command-bar presence
- **AND** a suffix match cannot authorize a shortened root
- **AND** valid source seven-field and native ten-field bodies remain byte-preserved
- **AND** required framing imposes no fixed child-count ceiling

#### Scenario: A declared control class hides an invalid control body

- **WHEN** a managed-form body retains a valid root and a valid control-class UUID but its control payload is unknown, incomplete or has inconsistent declared child counts
- **THEN** complete form admission and the bootstrap planner reject it before publication
- **AND** traversal validates nested child pairs, context menus, command bars, tooltips, additions and nested tables through schema-owned framing and existing typed readers
- **AND** control identities, auxiliary roles and functional-options prefixes are checked without resolving configuration-specific item names
- **AND** the compact source grammar is bound to its explicit source envelope and local identities rather than used as a fallback for a failed native record
- **AND** original body bytes remain unchanged and traversal imposes no fixed child-count ceiling

#### Scenario: Configuration assets use their declared contained owner

- **GIVEN** a Configuration descriptor whose properties/module-group UUID differs from its Configuration UUID
- **WHEN** declared root scripts or interface assets are admitted
- **THEN** their owner is the checked module-group UUID and the configuration registry identity remains unchanged
- **AND** nil, malformed, child-descriptor or unrelated owner identities are refused
- **AND** HomePageWorkArea, ClientApplicationInterface and both command-interface roles are parsed through complete portable typed models before their original bytes are retained
- **AND** every home-page form reference has an admitted descriptor and bundle
- **AND** declared counts are checked against the input rather than a fixed command-interface item ceiling
- **AND** both selected profiles reproduce all sixteen SI digests of the retained native 27 reference for the same public CF input

### Requirement: Publish the first SQL Server configuration atomically

The SQL Server executor SHALL apply the portable first-publication plan in
one checked serializable transaction. It SHALL retain the existing dry-run,
rehearsal, exclusivity and recovery behavior without fabricating an active
generation or invoking a platform executable. Existing-configuration apply
SHALL continue through its existing admission and restructuring rules.

#### Scenario: Own-created database receives its first configuration

- **GIVEN** an own-created database with empty Config and a complete admitted ConfigSave
- **WHEN** the exclusive apply runs
- **THEN** it locks and verifies every configuration, service and schema preimage before publication
- **AND** it binds the year-offset input and excludes conflicting existing extension state
- **AND** both planning and locked execution reject pending CAS/CASSave or extension registries for the initial path
- **AND** physical storage definitions and platform identity are checked under publication locks, so a saved plan cannot cross concurrent storage DDL
- **AND** it creates the typed physical tables, publishes service rows and schema, consumes the stage, and checks all outputs before commit
- **AND** a later no-stage apply changes no database state

#### Scenario: First-publication recovery

- **WHEN** a first-publication recovery artifact is requested with bytes
- **THEN** it preserves the exact source stage, configuration, service rows and schema before execution
- **AND** it never overwrites an existing recovery artifact
- **AND** restoring refuses changed published metadata or application records in newly created tables
- **AND** a successful restoration returns the exact pre-publication state in one transaction

#### Scenario: Rehearsal or late failure

- **WHEN** the first-publication transaction rehearses, observes source drift or fails a postcondition
- **THEN** all publication and physical DDL changes roll back
- **AND** unrelated existing application data remains unchanged

### Requirement: Preserve platform-owned housekeeping explicitly

The portable plan SHALL distinguish generated configuration service state
from preserved platform licensing and instance housekeeping. It SHALL NOT
copy or fabricate signed licensing records or machine identities from an
oracle. Declared module payloads that do not affect these caches SHALL be
preserved without re-encoding, including protected modules.

#### Scenario: Licensing bytes appear only in the reference

- **WHEN** a native reference creates opaque licensing or host-identity state
- **THEN** the portable plan explicitly reports that state as preserved
- **AND** application usability is verified separately from licensing-byte equality

#### Scenario: An unclassified staged row appears

- **WHEN** a row is neither an admitted descriptor, a required service row nor a declared asset of an admitted owner
- **THEN** bootstrap fails before publication instead of silently promoting that row

### Requirement: Validate required form root records before publication

Admission SHALL validate the complete typed grammar of required root
localized titles, event collections, command sets, property-bag entries and
trailer records. Modern appended root members SHALL be validated before a
temporary compatibility conversion discards them. Original bytes SHALL
remain unchanged.

#### Scenario: A valid envelope contains an unknown required root record

- **GIVEN** a valid native or explicit compact source form envelope
- **WHEN** a required root record is replaced by `{999}`, a declared count is inconsistent, or a property key and serialized value disagree
- **THEN** the complete reader and bootstrap planner fail before publication
- **AND** event head/tail identities, handler framing, command UUIDs, localized strings, navigator groups and mobile content use their shared typed schemas
- **AND** the retained valid native graph corpus and paired source writer grammars remain admitted
- **AND** unknown report-list profiles fail explicitly rather than being accepted as opaque braces

#### Scenario: A navigator declares malformed localized text

- **GIVEN** a valid root navigation group, optionally carrying a functional-options prefix
- **WHEN** either its Title or TooltipTitle is an unknown record, an incomplete language tuple, or an inconsistent localized-string count
- **THEN** the complete reader, native-layout validator and bootstrap planner reject it before publication
- **AND** both slots come from the group framing schema, including the declared prefix offset
- **AND** valid empty, multilingual and escaped-quote localized records remain admitted under the native and explicit source envelopes

### Requirement: Reconstruct initial subsystem trees

Initial configuration publication SHALL bind every nested subsystem to the
declared parent before resolving references. All subsystem descriptors SHALL
be reconstructed using the complete closed source graph; duplicate owners,
missing children, invalid names and unclassified assets SHALL fail before
publication. Registry flags, membership, single-command declarations,
picture properties and localized explanations SHALL be derived from that
graph and the native service cache layout.

#### Scenario: Subsystem with nested subsystems and a referenced catalog

- **GIVEN** a valid configuration with top-level and nested subsystems
- **WHEN** the portable first-apply planner constructs the service inventory
- **THEN** the registry encodes each actual owner and interface/help flags
- **AND** all subsystem membership, picture and explanation cache entries are generated from the descriptors
- **AND** the declared command-interface asset is preserved through its complete typed reader

### Requirement: Preserve native stored metadata name spelling

Registry publication SHALL distinguish a native stored metadata name from a
BSL identifier. Names representable verbatim by the shared source path policy
SHALL be preserved without lexical rewriting, including interior punctuation,
spaces and leading digits. Path navigation and names that would require source
path substitution SHALL be rejected before deriving a virtual descriptor path.
The portable source policy SHALL also reject edge whitespace/terminal periods
that the XML/Win32 path contracts normalize, and reserved Win32 device stems.
The closed stored and reconstructed source indexes SHALL reject distinct
metadata identities with the same case-insensitive logical full name before
selecting any reference target.
The strict identifier grammar of external-code consumers remains unchanged.

#### Scenario: Native import accepts a non-BSL identifier as a metadata name

- **GIVEN** a valid stored metadata descriptor with a path-safe name containing `#`, a space, a dot, a dash or a leading digit
- **WHEN** the initial planner reconstructs its descriptor and registry record
- **THEN** the exact name spelling and identity are preserved
- **AND** a dotted nested subsystem name is resolved relative to its exact declared owner, not split on punctuation
- **AND** the other native service cache and schema rows remain unchanged

#### Scenario: Dotted names make two distinct identities indistinguishable

- **WHEN** a root metadata name equals an inline or owned member's logical full name
- **THEN** both closed graph validation and closed source-index assembly reject the ambiguous binding before publishing any row

### Requirement: Bind separate descriptors across metadata families

Before reconstructing descriptor XML, the first-apply planner SHALL walk the
complete strict declared owner graph and bind separately stored descriptors
in their actual parent scope. Missing, cyclic, multiply declared or aliased
children SHALL fail before publication. The reconstructed closed source
inventory SHALL contain the admitted naming descriptors at their exact paths.
Naming a descriptor SHALL NOT admit unimplemented service, physical or asset
consequences.

#### Scenario: A Report or DocumentJournal declares an owned Form

- **GIVEN** a valid staged native descriptor tree with a separately stored form
- **WHEN** the planner constructs its closed metadata context
- **THEN** the form name resolves from the actual declared identity and scope
- **AND** an unimplemented owner family still refuses before publication
- **AND** missing or duplicate form ownership refuses without selecting a fallback name

### Requirement: Admit complete measured initial Style body records

The initial planner SHALL derive a Style's registry record from its complete
descriptor, retain only its declared optional body row, and validate that
body's complete typed grammar, item identities and references against the
closed StyleItem descriptor inventory. The body revision SHALL follow the
selected native platform rather than the configuration compatibility mode.
No physical table or other service cache SHALL be fabricated for Style.

#### Scenario: A first application introduces a Style

- **GIVEN** a complete empty or populated Style descriptor on either measured platform
- **WHEN** the first-application planner derives the service rows
- **THEN** the registry includes the Style and its own name
- **AND** the valid declared body is promoted unchanged if present
- **AND** measured RGB, web, Windows, automatic and 8.5 palette colors, typed references, fonts, borders and the 8.5 brand record are admitted through the same complete grammar
- **AND** missing/incorrectly typed references, duplicate items, wrong suffixes, inconsistent counts or unrepresented body fields refuse before publication

#### Scenario: A 2.21 source has no FirstBrand item

- **WHEN** its standalone Style body is packed from XML
- **THEN** it uses the platform 8.5 body revision and the explicit absent-brand trailer
- **AND** 2.20 source continues to use its distinct measured revision

### Requirement: Preserve declared Role rights on first application

The initial planner SHALL reconstruct each complete Role descriptor and
register its identity. Its optional rights body SHALL be validated by the
shared native rights grammar and bound to the closed staged metadata
inventory before publication. Declared rights, restriction conditions,
restriction fields and templates SHALL remain unchanged; a malformed or
unbound object, right or restriction SHALL fail before publication.
The measured Role-only change SHALL NOT create schema objects or
additional service-cache rows.

#### Scenario: First application of empty, populated and default roles

- **GIVEN** a valid configuration containing an empty role and a role with rights on declared objects
- **WHEN** the first-application planner generates the new service state
- **THEN** each role is registered once and the optional validated rights body is preserved unchanged
- **AND** both the native descriptor and rights references resolve to their exact declared metadata identities
- **AND** other native service rows and schema remain identical to the matched Role-free control

#### Scenario: A rights body has a malformed or unbound reference

- **WHEN** the body contains an unknown object, wrong nested slot family, unknown right, malformed restriction or duplicate identity
- **THEN** the planner refuses the staged configuration without publishing any row

### Requirement: Generate the measured initial IntegrationService relations

The first-application planner SHALL reconstruct the complete empty-channel
IntegrationService descriptor and validate its generated manager identity.
It SHALL allocate the three owner-specific settings/message-body/external
message-body relations in native order, generate the exact declared native
physical schema, and publish the registry and manager TypeIndex slot.
The initial tables SHALL be empty. No external service connection, message,
unrepresented channel behavior or unrelated cache fact SHALL be fabricated.

#### Scenario: A complete IntegrationService without channels is first published

- **GIVEN** the generated Coverage IntegrationService on either measured profile
- **WHEN** the platform-free planner publishes its initial state
- **THEN** the three consecutive table definitions equal the native layouts
- **AND** the composed allocation and schema order places them after DocumentJournal and before Bot queues
- **AND** the exact manager type pair occupies slot zero and no initial application rows are created

### Requirement: Generate initial calculation chart and register state

The initial planner SHALL bind the complete measured calculation chart and
register descriptors to their declared generated types, recorder and chart
identities, and generate exact native DBNames, schema, registry, service
cache and XDTO records. The leading and action-period displacing standard
relations, displacement number relation and base-period register fields
SHALL follow the measured metadata semantics, not individual object names.

#### Scenario: Initial calculation chart and recorder-bound registers

- **GIVEN** the valid generated Coverage chart and register variants
- **WHEN** the first-publication planner binds their physical and generated graph
- **THEN** the native chart and register table definitions and XDTO records match on both platform profiles
- **AND** no application row is created for the measured empty relations
- **AND** unbound identities and unsupported physical effects refuse before publication
