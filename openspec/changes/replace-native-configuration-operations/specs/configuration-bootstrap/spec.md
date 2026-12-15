## ADDED Requirements

### Requirement: Publish admitted ordinary initial common attributes

An ordinary first-publication plan SHALL verify the complete CommonAttribute
descriptor and content/use map in the held configuration graph. It SHALL allocate
each applicable shared field and measured index identity once and include its
typed physical fields and XDTO properties in the admitted owner family. It SHALL
not change existing incremental admission or infer a separator system schema.

#### Scenario: Inactive separation options

- **GIVEN** an ordinary shared attribute with DataSeparation disabled and no separation references
- **WHEN** the descriptor retains a Separate setting for users, authentication or configuration extensions
- **THEN** the original setting SHALL survive publication without introducing separator fields or changing the ordinary schema, indexes and service records
- **AND** active separation, unknown settings and conditional separation remain outside this route.

#### Scenario: Ordinary shared fields and indexes

- **GIVEN** a complete ordinary first configuration with common attributes and admitted physical owners
- **WHEN** the shared first-publication plan is generated on either measured profile
- **THEN** each applicable shared field has one native name and the measured owner layout and indexes
- **AND** unused and explicitly excluded attributes remain absent from those physical owners
- **AND** File, PostgreSQL and MSSQL use the same typed publication model.
- **AND** admitted Catalog/Document layouts, unindexed InformationRegister shared attributes and measured non-splitting AccumulationRegister shared indexes retain their distinct native field and index identities.

#### Scenario: Unsupported owner, separator or malformed shared field

- **WHEN** the content/use map requires an unrepresented physical owner or data separation, or a shared indexed field has an invalid key or XDTO name
- **THEN** the plan refuses before publication without modifying the held stage, security or tenant state.
- **AND** unmeasured register index combinations and duplicate emitted XDTO property names refuse rather than silently omitting a declared index or property.

### Requirement: Generate first-configuration service state

First application SHALL produce a backend-independent plan containing the
configuration's schema and required service information for the measured
ordinary Language, CommonModule, Catalog and Document scope, including admitted
declared attributes and tabular members. It SHALL represent
an empty active configuration explicitly, without an invented previous
generation. The executor SHALL publish configuration, schema and service
changes as one verified operation without invoking native ibcmd.

#### Scenario: Initial language and common module

- **GIVEN** an empty active configuration and a complete admitted stage with a language and a common module
- **WHEN** the first-configuration plan is built
- **THEN** it creates the sixteen native service-information rows and a version entry for each
- **AND** it initializes MobileVersions.dat with the planned generation
- **AND** both platform profiles reproduce the independently measured cache semantics

#### Scenario: Initial catalogs and documents

- **GIVEN** a complete staged configuration containing admitted Catalog and Document objects
- **WHEN** initial schema and caches are generated
- **THEN** all objects of each family are traversed together, without an incremental one-object-per-kind limit
- **AND** physical tables, DBNames and all affected service rows are generated using the shared models
- **AND** initial maps use their complete measured insertion history and do not require a fabricated old neighbour
- **AND** either supported profile reproduces its independently measured native schema and cache results

#### Scenario: Declared first-publication owner members

- **GIVEN** complete Catalog and Document descriptors with declared attributes,
  tabular sections and section attributes on either supported profile
- **WHEN** the shared first-publication planner resolves their member identities,
  type patterns, references and section envelopes
- **THEN** all physical main tables are allocated first, followed by each
  owner's members in measured order
- **AND** the typed line-number length drives the physical section field and
  XDTO row limit; complete registry, DBNames, schema and caches are coherent
- **AND** malformed member/envelope/identity or unsupported unrelated owned
  collections fail before publication, with original/backup state unchanged.

#### Scenario: Physical metadata needs additional generation

- **WHEN** a staged family needs physical tables or nonempty service-cache structures
- **THEN** its schema and service changes must be generated before publication
- **AND** an unimplemented family fails before any writes and remains incomplete acceptance work
- **AND** the executor cannot substitute configuration-row promotion for those changes

#### Scenario: Measured initial static registry-only descriptors

- **GIVEN** a complete ordinary stage containing the measured descriptor-only
  DocumentNumerator, FunctionalOptionsParameter, Interface, StyleItem and
  profile-appropriate PaletteColor families with their closed references
- **WHEN** the portable first plan verifies the complete AST against the
  actual stored root layout and constructs the registry
- **THEN** each admitted owner has exactly its measured flags and position
  in root traversal and first-use class order
- **AND** no other SI payload, DBNames, physical schema or platform-owned
  state is generated on behalf of these registry-only owners
- **AND** unclassified fields, paths, names, child objects, generated types,
  auxiliary assets or unbound references refuse before any publication

#### Scenario: Declared initial DefinedType domains

- **GIVEN** a complete ordinary stage with admitted descriptor-only
  DefinedType roots, optionally consumed by typed Catalog/Document members,
  on either measured profile
- **WHEN** the portable first plan verifies the closed stored descriptors
  and resolves their type graph
- **THEN** the registry and TypeIndex retain each owner and generated
  identity, and TypeSets contains its exact declared pattern in measured
  collection order after the global reference set
- **AND** the constants name is reserved once without creating a constants
  table; other service state and physical allocation remain coherent
- **AND** physical field and XDTO domains use the resolved alias type
  while the descriptor retains its own alias identity
- **AND** HelpProps retains declared alias occurrences on the attribute,
  section and owner, reverse occurrences and both native ordered global
  key summaries without deduplicating distinct member uses
- **AND** unresolved, cyclic, unadmitted nested definitions, duplicate
  generated or reserved identities, additional opaque assets or unknown
  layouts refuse before publication; general represented acyclic graph
  traversal has no locally chosen depth limit.

#### Scenario: Measured initial InformationRegister relations

- **GIVEN** a complete ordinary stage with measured independent
  nonperiodical/periodical or nonperiodical single-recorder
  InformationRegister descriptors and declared members
- **WHEN** the portable first plan binds the register members, recorder,
  generated identities and typed data domains in its closed graph
- **THEN** it constructs exactly the measured dimension/recorder/period
  keys, physical and virtual slice relations, allocation census, registry,
  owner map, TypeIndex/TypeSets, HelpProps and XDTO record/set/key state
- **AND** the new register relations contain no invented application rows,
  retaining exact preimage/rollback and repeat guarantees on every backend
- **AND** only the measured dormant native FillValue and ineffective
  period-filter encodings may be projected for strict AST comparison;
  the original staged bytes are preserved
- **AND** unmeasured indexed/master/recorder/history/owned or dependent
  layouts and unknown or inconsistent metadata refuse before publication.

#### Scenario: Measured initial AccumulationRegister relations

- **GIVEN** an ordinary complete stage with measured balance or turnover
  accumulation registers, represented document recorders and typed members
- **WHEN** the portable first-publication plan binds the immutable metadata
  and storage preconditions
- **THEN** it constructs measured movement, totals, aggregate and option
  relations, allocation ledger, physical index keys, registry, generated
  types, names, recorder-owner map and XDTO state
- **AND** only the measured split option seed is created, with its logical
  calendar date encoded in each backend without shifting it twice
- **AND** unrepresented recorder membership, unbounded index keys,
  unmeasured resource, splitting/index or dependency combinations and
  auxiliary/opaque state refuse before publication without changing the
  existing stage or backup.

#### Scenario: Descriptor and identity scope

- **GIVEN** a first stage with an unclassified signature, unadmitted nested metadata, malformed descriptor or DBNames/DBSchema delimiters, aliased metadata/generated UUID, duplicate case-insensitive qualified metadata name or unresolved non-main schema state
- **WHEN** the shared first plan validates its inputs
- **THEN** it refuses before returning a publication plan
- **AND** the source preimage is unchanged and no platform security, licensing or identity state is created or rewritten

#### Scenario: Unrelated service and application state

- **GIVEN** a valid ordinary first stage with existing unrelated service rows
- **WHEN** the backend-independent planner prepares the promotion and derived service updates
- **THEN** no unrelated service payload, row header or schema entry is overwritten
- **AND** an executor must separately bind actual application and extension preimages before publication
- **AND** no missing physical context is interpreted as authorization to publish

#### Scenario: Malformed configuration service row

- **WHEN** version or versions is malformed, compressed framing is incomplete, counts or UUIDs are invalid, or the version conflicts with the descriptor or selected platform
- **THEN** the initial plan fails before schema or service publication
- **AND** unknown feature IDs and unclassified inventory entries cannot be published
- **AND** absent optional module bodies remain admissible when their ordinary initial inventory is consistent

#### Scenario: Invalid physical descriptor projection

- **WHEN** a declared physical descriptor has an unknown owner tag, a stored UUID mismatch or no complete physical plan
- **THEN** metadata-model admission rejects it before publication
- **AND** positional slot projections alone cannot authorize it
- **AND** declared Catalog and Document object/manager modules use existing asset routes and preserve their payloads

### Requirement: Publish the first SQL Server configuration atomically

The SQL Server executor SHALL apply the portable first-publication plan in
one checked serializable transaction. It SHALL retain dry-run, rehearsal and
exclusivity behavior and record a selective first-publication preimage without
fabricating an active generation or invoking a platform executable.
Existing-configuration apply SHALL continue through its existing admission
and restructuring rules. Exact build 8.5.1.1529 is admitted for first
publication only; this does not admit its existing-generation write routes.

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
- **THEN** it preserves the exact source stage and changed service rows and schema before execution
- **AND** it never overwrites an existing recovery artifact
- **AND** it records layout and source/output fingerprints and created table names without copying unrelated records
- **AND** it does not generate a destructive post-commit inverse without proof of exact ownership and catalog identity

#### Scenario: Rehearsal or late failure

- **WHEN** the first-publication transaction rehearses, observes source drift or fails a postcondition
- **THEN** all publication and physical DDL changes roll back
- **AND** unrelated existing application data remains unchanged

### Requirement: Publish the first File configuration atomically

The own File executor SHALL consume the validated ordinary first-publication
plan through its held descriptor, bound to both physical and semantic source
identities. Configuration promotion, derived service data, the two schema
tables and newly created ordinary application definitions SHALL be published
in one verified private generation. It SHALL retain unrelated rows and pages
and the complete pre-publication backup, without invoking the platform.

#### Scenario: First ordinary publication and repeat

- **GIVEN** an empty active configuration and a complete admitted Language,
  CommonModule, Catalog and Document stage with admitted declared members
- **WHEN** `infobase config apply` runs with the File path and a named
  supported target platform
- **THEN** active configuration, service state and empty application tables
  verify, the stage is consumed, and the pre-publication file is the backup
- **AND** repeating apply with no stage changes neither file nor backup

#### Scenario: Ambiguous first-publication target profile

- **GIVEN** a nonempty first stage, including an 8.5.1 target with a
  configuration kept in 8.3.27 compatibility
- **WHEN** the target platform is omitted or only a source XML dialect is named
- **THEN** publication is refused without replacing the file or backup
- **AND** a checked no-op with an empty stage does not require a publication profile

Named targets SHALL also be resolved from explicit database bindings, environment
or configuration settings using the established settings precedence. Equivalent
Windows path spellings SHALL not lose a File binding; conflicting declarations
for equivalent paths SHALL refuse. Combined create/apply SHALL select the same
declared target before creation and preserve the actual created profile.

#### Scenario: Unclassified extension state or existing change

- **WHEN** a first-file stage has unresolved extension/CAS rows, unclassified
  registry field or index definitions, a non-main schema generation, a changed preimage, or
  conflicting application table names
- **THEN** publication is refused without replacing the source or backup
- **AND** an existing-configuration change or a forced dynamic operation is
  not admitted by this executor

#### Scenario: Create and apply on a File path

- **GIVEN** an explicit File path and supported staged source
- **WHEN** `infobase create --apply` successfully creates and stages it
- **THEN** it invokes this same own executor on the exact requested path and
  creation profile
- **AND** a subsequent apply refusal retains the created database and reports
  both outcomes, without silently switching to another backend

### Requirement: Publish measured initial singleton Constants and FunctionalOptions

The portable first-publication planner SHALL generate a complete typed
singleton relation for each admitted Constant. The executor SHALL bind
each seed, relation definition and complete postimage to the same held
source and ordinary publication guard. FunctionalOptions SHALL require
an admitted Boolean Constant or Boolean InformationRegister resource
location and a closed registered content graph.

#### Scenario: Location on an information register resource

- **GIVEN** an admitted initial register with one Boolean resource referenced by a FunctionalOption, including a register declaring its own command
- **WHEN** the planner resolves the location and validates the content
- **THEN** the location binds uniquely to the persistent Boolean field of the registered resource without creating additional physical state
- **AND** a dimension, an unrepresented location, an aliased metadata identity or a non-Boolean resource is rejected before publication

#### Scenario: Ordinary singleton first application

- **GIVEN** a first ordinary stage containing measured Constant types and optionally FunctionalOptions stored in Boolean Constants, including a declared Boolean type
- **WHEN** the first configuration is applied
- **THEN** adjacent table/field allocations, native default cells and singleton record keys, indexes, generated types, declared-type use, visibility and service caches verify before publication
- **AND** visible Content targets follow measured registry/hash traversal without losing the complete descriptor, unrelated records or the original preimage
- **AND** repeating the exclusive apply with no stage changes no state

#### Scenario: Unrepresented singleton or option state

- **GIVEN** a malformed or unrepresented Constant descriptor, unsupported form or history effect, unresolved/non-Boolean option location, unadmitted content identity or a changed seed preimage/postimage
- **WHEN** the planner or executor checks the first stage
- **THEN** it refuses without publication or loss of unrelated data
- **AND** populated pending-generation repair, unmeasured register-backed stores and later structural changes remain outside this contract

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

### Requirement: Publish measured ordinary common resources

An ordinary first-publication plan SHALL admit completely described common
pictures and TextDocument/BinaryData common templates using the same payload
codecs as source conversion. It SHALL preserve each verified packed body and
generate only the corresponding registry records, with no unrelated physical
or service changes.

#### Scenario: Empty and populated resources on both profiles

- **GIVEN** an otherwise admitted first configuration containing common pictures and scalar templates
- **WHEN** its own first-publication plan is generated
- **THEN** each owner has its measured ordinary registry entry in native root order
- **AND** every declared body is validated and promoted without re-encoding
- **AND** empty resources without a body remain valid, and all unrelated application rows and services remain unchanged

#### Scenario: Ambiguous or unmeasured resource

- **WHEN** a resource has malformed descriptor or payload framing, an unknown template kind, conflicting identity or an undeclared suffix
- **THEN** the plan refuses before any backend publication

### Requirement: Publish measured initial command groups and common commands

The ordinary first-publication planner SHALL prove the complete stored
CommandGroup and CommonCommand descriptors and derive their native registry,
HelpProps and command properties in the measured insertion order, without
changing unrelated schema, DBNames or service state. It SHALL preserve any
verified declared CommonCommand command module unchanged.

#### Scenario: Named and native command group with measured properties

- **GIVEN** an admitted first stage containing complete CommandGroup and CommonCommand descriptors, optionally a declared command module and measured picture/parameter references
- **WHEN** the own first-publication plan is made
- **THEN** it emits the typed command properties and group HelpProps in native hash order, preserves descriptor and verified module/picture payloads, and consumes the same held stage atomically
- **AND** repeating exclusive apply with no stage changes no state

#### Scenario: Unrepresented command state

- **WHEN** a command group reference is unbound, its descriptor or module framing is malformed, its explicit picture/parameter identity is invalid or an asset is outside the measured role
- **THEN** the plan refuses before publication and preserves all original state
- **AND** measured explicit opaque picture and parameter UUIDs are preserved as identities, not treated as missing named metadata or guessed owners
- **AND** command help bodies, command interfaces, owned physical commands and later-generation recovery remain outside this contract

### Requirement: Publish ordinary empty external data source declarations

On the measured first-generation profiles, with configuration compatibility
matching 8.3.27 and 8.5.1 respectively, the planner SHALL accept a closed
ordinary ExternalDataSource root descriptor with exactly its three generated
type pairs and no nested sources, assets or connection state. It SHALL derive
the measured TypeIndex section, one empty shared parameter relation, and the
initial owner service inventory bound to the held ConfigSave generation.
This admission excludes updating existing external data sources or connections.

#### Scenario: First publication of ordinary empty roots

- **GIVEN** an empty target, a complete ordinary first stage, and one or multiple verified empty ExternalDataSource descriptors in a measured cohort
- **WHEN** the first-publication plan is generated
- **THEN** each owner contributes its complete type index and initial empty owner-state file, the shared relation is empty, and the owner vector is bound to the staged generation
- **AND** unrelated application and service data are preserved

#### Scenario: Empty external sources among other measured first-publication families

- **GIVEN** a fresh target with a build-bound first-publication plan and an exact compatibility match
- **WHEN** ordinary empty external sources accompany other represented families, including enumerations
- **THEN** the planner allocates the single shared relation after catalog members and before document members, preserving the index and initial records of every other owner
- **AND** the generic planner, retained reconstruction and nested external source admission retain their existing boundaries

#### Scenario: Unknown or pre-existing external data source state

- **WHEN** the stage has nested source objects, unrepresented auxiliary state, unmeasured metadata families or compatibility, or the target has any pre-existing external data source service state or parameter relation (including case variants)
- **THEN** the planner refuses before publication rather than interpreting or manufacturing connection state

### Requirement: Publish catalog and document Help with a literal search index

On initial publication the planner SHALL validate declared Catalog and
Document Help bodies and preserve their stored bytes. It SHALL bind HelpProps
to the owner and generate the three HelpSearch streams per declared language
from the staged versions and visible text. Missing native linguistic variants
SHALL remain explicit in the publication report.

#### Scenario: Indexed Help page

- **GIVEN** a declared Catalog or Document with a well-formed Help body and a non-nil version
- **WHEN** the planner builds initial services
- **THEN** the page reference precedes the reference type in HelpProps, and document IDs, owner URLs, versions, titles and literal positions agree across the three streams

#### Scenario: Unversioned Help page

- **WHEN** a stored Help body has a nil entry in the complete version map
- **THEN** the planner preserves the body and its HelpProps reference and omits the search document without leaving a gap in the remaining IDs

#### Scenario: Invalid Help

- **WHEN** framing, owner, version coverage, decoded page text or attachment data cannot be validated
- **THEN** the planner refuses before publication

### Requirement: Publish common forms on first application

The shared first-application planner SHALL derive CommonForm registry flags,
form type and localized presentation entries from the verified descriptor.
It SHALL retain an admitted managed form bundle byte for byte and validate
all declared roles before it returns a plan. This contract does not change
the tolerant reader used for standalone export.

#### Scenario: Managed form in an empty infobase

- **GIVEN** an empty target and a complete stage with a managed common form
- **WHEN** the planner verifies its identity, envelope, sections, root and controls
- **THEN** it SHALL publish the declared bundle unchanged and reproduce the measured service rows without adding a physical table

#### Scenario: No body declared

- **GIVEN** a verified ordinary or managed CommonForm with no body listed or stored
- **WHEN** the planner builds its initial service records
- **THEN** it SHALL retain the form type and presentation without synthesizing a bundle

#### Scenario: Unverified or inconsistent form

- **GIVEN** an inconsistent inventory, an ordinary form body, an unaccounted asset or an unmeasured managed form record
- **WHEN** the planner inspects the stage
- **THEN** it SHALL refuse before returning a publication plan and leave active data untouched

### Requirement: Preserve portable common form names and complete command revisions

Initial CommonForm publication SHALL preserve each stored name as a single
verbatim portable source path segment. It SHALL reject path substitution,
ambiguous or duplicate names and malformed synonym language keys. This rule
does not change identifier requirements for other metadata families.

#### Scenario: A stored form name includes a colour value

- **GIVEN** a stored common form name with an embedded number sign
- **WHEN** a configuration is first applied on either supported family
- **THEN** the initial registry SHALL retain the entire name
- **AND** names containing path separators or device aliases SHALL be refused.

#### Scenario: A modern command declares multiple action bindings

- **GIVEN** a modern form command with its declared action bindings
- **WHEN** the initial planner checks the command
- **THEN** it SHALL check the revision-specific length and both appended option values
- **AND** it SHALL read the current row setting before the appended options and reject truncated or extended records.

### Requirement: Preserve declared Role rights on first application

The initial planner SHALL reconstruct each complete Role descriptor and
register its identity. Its optional rights body SHALL be validated by the
shared native rights grammar and bound to the closed staged metadata
inventory before publication. Declared rights, restriction conditions,
restriction fields and templates SHALL remain unchanged. A malformed or
unbound object, right or restriction SHALL fail before publication.
The measured Role-only change SHALL NOT create schema objects or
additional service-cache rows.

#### Scenario: First application of empty and populated roles

- **GIVEN** a valid configuration containing an empty role and a role with rights on declared objects
- **WHEN** the first-application planner generates the new service state
- **THEN** each role is registered once and the optional validated rights body is preserved unchanged
- **AND** both the native descriptor and rights references resolve to their exact declared metadata identities
- **AND** other native service rows and schema remain identical to a matched control without the target Role

#### Scenario: A rights body has a malformed or unbound reference

- **WHEN** the body contains an unknown object, wrong nested slot family, unknown right, malformed restriction or duplicate identity
- **THEN** the planner refuses the staged configuration without publishing any row

#### Scenario: Duplicate attributes and misplaced permissions

- **WHEN** two stored codes select the same standard attribute on the same owner, a root right is bound to a metadata object or the Configuration has an incomplete launch-mode group
- **THEN** the planner SHALL refuse the body before publishing any row
- **AND** complete mode groups, legacy groups without the analytics client and omitted groups anchored by SaveUserData SHALL remain readable

### Requirement: Bind event subscriptions to initial registry owners

For first application on both profiles the planner SHALL publish a measured
EventSubscription as a registry-only owner after exact descriptor reconstruction
in the closed staged graph. It SHALL require concrete, distinct source types
with a measured event and a valid handler identifier owned by a declared common
module with a stored body. It SHALL NOT infer handler implementations from BSL
text or claim that a runtime call has succeeded.

#### Scenario: Closed event subscription on a supported source
- **GIVEN** staged document, catalog or information-register record set sources and a declared common module
- **WHEN** a subscription with a measured source and event is applied to an empty configuration
- **THEN** it adds one registry record and preserves the original descriptor
- **AND** no other service payload, table or schema changes relative to the matched control

#### Scenario: Unbound or ambiguous subscription
- **GIVEN** a missing or duplicate source, an unmeasured event pairing, an unsuitable handler or an extra asset
- **WHEN** initial publication is planned
- **THEN** planning fails before publication without discarding the unrepresented data

### Requirement: Publish inline information register commands

Initial publication SHALL preserve a descriptor-only command owned by a
verified information register in both the metadata registry and the command
property map. The command SHALL NOT occupy a register column, index or type
slot. The planner SHALL check the owner, descriptor identity, references
and full stored projection before constructing the publication plan.

#### Scenario: Initial register with an inline command
- **GIVEN** a supported information register with an inline command and no command module
- **WHEN** the planner verifies its stored graph on either profile
- **THEN** the registry includes the command after the register fields with the register as parent
- **AND** the typed command properties follow the common commands and groups in the insertion phase
- **AND** the register relations and other service rows are unchanged from a matched control

#### Scenario: Invalid inline command
- **GIVEN** an unresolved command group, an aliased member identity or an extra unrepresented command asset
- **WHEN** initial publication is planned
- **THEN** the planner refuses the complete change before any database write

### Requirement: Bind managed forms of initial physical owners

Initial application SHALL bind separately stored managed Catalog and Document
forms to one checked owner, including their descriptors, bodies, identities,
registry entries and service roles. Incremental creation remains independent.

#### Scenario: First managed form of a catalog or document
- **GIVEN** a declared form with its complete descriptor and managed bundle
- **WHEN** the schema and service plan is built for either platform profile
- **THEN** the form belongs to its parent after inline members in the registry
- **AND** referenced forms have measured role properties after the physical owners
- **AND** the stored name is preserved verbatim as a single portable source path segment, including punctuation such as the color marker `#`
- **AND** the original payload is retained without allocating any form column

#### Scenario: Invalid ownership or incomplete publication
- **GIVEN** two owners of a form, a missing or malformed bundle, an unbound role reference, or an unrepresented descriptor field
- **WHEN** the initial publication is planned
- **THEN** planning fails before database mutation

### Requirement: Preserve initial deferred catalog indexes

On initial application the planner SHALL bind a Catalog's AdditionalIndexes
asset to that owner. It SHALL retain its staged body, append the measured
logical declarations to DBSchema in source order and leave the immediate
physical table and index plan unchanged.

#### Scenario: Declared standard and owned keys

- **GIVEN** one or more indexes with supported standard keys, allocated attributes and included fields
- **WHEN** the initial catalog is applied
- **THEN** the ordered key and include lists reference fields on the owning table
- **AND** Ref, Parent, Owner and IsFolder resolve to ID, ParentID, OwnerID and Folder only when present in the physical layout
- **AND** one NewGen.AdditionalIndexes property names precisely the deferred declarations
- **AND** no deferred index appears in the physical create plan

#### Scenario: Invalid declaration or property

- **GIVEN** an invalid owner, duplicate identity, inconsistent counted body, unknown field or inconsistent index linkage
- **WHEN** the descriptor or DBSchema is checked
- **THEN** planning fails before any publication
- **AND** existing-generation creates do not inherit first-application asset support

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

### Requirement: Publish plain report and data processor owners

An initial plan SHALL account for each admitted Report and DataProcessor
in the registry, generated type index, localized presentations and form
reference properties without allocating application tables.

#### Scenario: Plain owners alone or with ordinary tables
- **GIVEN** fully reconstructed descriptors with distinct Object and Manager types and no nested assets
- **WHEN** planning first application on either supported profile
- **THEN** the type slots follow the measured order, the reference properties are nil, and no owner is present in NamesTables

#### Scenario: Mixed owner explanations
- **GIVEN** localized explanations on catalogs, documents, reports and processors in the initial root
- **WHEN** the presentation cache is assembled
- **THEN** each root identity has its own localized value in the explanation section
- **AND** the incremental writer still rejects unknown existing keys

#### Scenario: An owner needs an unverified side effect
- **GIVEN** an unsupported owned collection, unresolved form, storage or schema reference, or an aliased generated identity
- **WHEN** the initial descriptors are verified
- **THEN** the plan fails before publication

### Requirement: Publish declared DataProcessor tabular sections

First application of an ordinary configuration on 8.3.27 or 8.5.1 SHALL preserve
the declared DataProcessor members in the shared File, PostgreSQL and SQL
Server plan without allocating application tables for them.

#### Scenario: Section with or without attributes

- **GIVEN** a DataProcessor with a declared tabular section and distinct generated type pairs for the section and its row
- **WHEN** the initial configuration is applied
- **THEN** the registry SHALL bind the section to its processor and each declared attribute to its immediate owner
- **AND** TypeIndex SHALL retain the processor's Object and Manager pairs and the section's TabularSection and TabularSectionRow pairs in order, even when the section has no attributes

#### Scenario: A processor member refers to a defined type

- **GIVEN** a processor attribute and a section column using one defined type
- **WHEN** the configuration is first applied with or without physical owners
- **THEN** the service properties SHALL record each direct and reverse dependency, including both uses on the processor and the column's use on the section

#### Scenario: Incomplete or conflicting section identities

- **GIVEN** a missing or aliased generated identity, or a section whose declared ownership differs from the metadata index
- **WHEN** the first-publication plan verifies the processor
- **THEN** it SHALL refuse before writing configuration, schema or service rows and leave the staged input unchanged

### Requirement: Publish a BusinessProcess section with a Boolean column

First application on 8.3.27 and 8.5.1 SHALL preserve the section and its
declared column on File, PostgreSQL and SQL Server.

#### Scenario: A Boolean column with or without an enumeration choice parameter

- **GIVEN** a BusinessProcess linked to its Task with a declared tabular section and Boolean column
- **WHEN** the initial configuration is applied
- **THEN** DBNames and DBSchema SHALL identify the section table, its process owner and the Boolean field
- **AND** the physical row key SHALL be unique within the owning process
- **AND** the registry, TypeIndex and XDTO SHALL preserve member ownership and the declared section and row types
- **AND** subsequent export SHALL retain the choice parameter when present

#### Scenario: Inconsistent process section

- **GIVEN** a missing or conflicting generated row identity or an unknown column type
- **WHEN** the first-publication plan verifies the process
- **THEN** it SHALL refuse before changing configuration, schema, service rows or staged input

### Requirement: Retain measured historical form bodies in initial publication

The initial planner SHALL validate retained historical managed forms against
their stored container, root, control and section grammars. A derived view
used to check typed records SHALL NOT replace stored bytes or change the
source writer or the XML dialect selected for the target.

#### Scenario: A stored form predates the target dialect

- **GIVEN** a container 2 root 37 HTML field or container 3 root 42 dynamic
  list table or root 46 standard object field in a supported initial bundle
- **WHEN** the original records and the complete typed validation view agree
- **THEN** apply SHALL publish the original bundle with its command bar,
  navigator where present, visibility and binding records intact.

#### Scenario: Export normalization would hide invalid input

- **GIVEN** an undeclared root pairing, broken command placeholder, invalid
  historic navigator, unsupported control or a truncated or surplus record
- **WHEN** the initial planner validates the form
- **THEN** it SHALL refuse before publication even if the export reader can
  still emit XML.

### Requirement: Publish measured account charts

On first application the planner SHALL validate the complete staged
ChartOfAccounts descriptor and its generated identities before publishing
the account relation, registry, type information and service rows.

#### Scenario: Account charts without extra dimensions
- **GIVEN** a measured chart on either supported profile with optional order and supported shared fields
- **WHEN** a first application is planned
- **THEN** the plan contains the typed Acc table, its indexes and generated services, with the measured shared counter reservation after Consts

#### Scenario: Unrepresented chart effects
- **GIVEN** a chart with unrepresented children, extra dimensions, history, unsupported lengths or a generated identity collision
- **WHEN** a first application is planned
- **THEN** planning fails before any publication

### Requirement: Publish measured charts of calculation types

First application SHALL verify the supported calculation chart and its
eleven named generated type pairs before publishing the CKinds family.

#### Scenario: Chart with an action period
- **GIVEN** a checked chart with ActionPeriodUse on either profile
- **WHEN** the planner allocates the chart and shared fields
- **THEN** the chart has LeadingCK and DisplacedCK with the corresponding numbered CKindsDN relation
- **AND** the leading type refers to the chart when its domain has a single member

#### Scenario: Unsupported calculation chart
- **GIVEN** a chart with aliased type identities or unrepresented dependencies or children
- **WHEN** initial application is planned
- **THEN** the plan fails before publication

### Requirement: Publish measured charts of characteristic types

First application SHALL verify supported characteristic chart layouts and
bind each characteristic type to its declared string pattern and reference.

#### Scenario: Characteristic chart with a bounded string type
- **GIVEN** a supported plain or hierarchical chart on either profile
- **WHEN** the planner builds the first generation
- **THEN** it creates the Chrc relation and indexes with the correct hierarchy, type pattern, generated type order and XDTO properties

#### Scenario: Unrepresented characteristic chart layout
- **GIVEN** an unsupported value pattern, folder order or string length
- **WHEN** the planner builds the first generation
- **THEN** the operation fails before publication

### Requirement: Publish document journals with measured registration links

The planner SHALL resolve the registered document graph, verify named
journal types, and produce the corresponding relation and service rows.

#### Scenario: Journal with standard fields
- **GIVEN** a journal registering a staged document with supported number type and length
- **WHEN** a first generation is planned on either profile
- **THEN** it includes the journal table, unique document and date indexes, and the document relationship and type service rows

#### Scenario: Journal without a valid registration
- **GIVEN** an empty registration, duplicate document, unrepresented column or form
- **WHEN** the journal is planned
- **THEN** the entire plan is rejected before publication

### Requirement: Initial service descriptors without runtime state

The first publication SHALL preserve a closed HTTPService, WebService,
XDTOPackage or SessionParameter as a registry owner on both supported
profiles when its complete descriptor is reproducible and no separately
stored asset or child is declared.

#### Scenario: A session parameter and service definitions

- **GIVEN** a configuration with these descriptors and an otherwise identical control
- **WHEN** the initial planner validates and publishes them
- **THEN** their registry records SHALL follow the root collections and the remaining service payloads, schema and DBNames SHALL match the control.

#### Scenario: The descriptor has an extra body or an unrepresented child

- **WHEN** the initial planner checks the closed inventory
- **THEN** it SHALL fail before producing a publication plan.

### Requirement: Manager types for service and storage declarations

First publication SHALL bind the single generated manager of WSReference
and SettingsStorage to its descriptor and publish it in TypeIndex. Managers
SHALL contribute no DefinedType pattern or physical table.

#### Scenario: Standalone manager

- **WHEN** a closed SettingsStorage or WSReference reaches first application
- **THEN** the manager SHALL have slot zero and the global constants name SHALL be reserved for SettingsStorage alone of these two families.

#### Scenario: Duplicate manager identity

- **WHEN** a manager type or value identity aliases any other metadata identity
- **THEN** application SHALL fail before publication.

### Requirement: Initial integration and bot relations

The planner SHALL allocate the three empty relations for every channel-free
IntegrationService with an empty address and one empty incoming queue per
Bot, independently of its predefined flag.

#### Scenario: Several service owners

- **WHEN** the initial root contains several integrations and bots
- **THEN** the owner-specific integration triplets SHALL precede the bot queues in DBNames and DBSchema and each integration SHALL have one manager slot.
- **AND** the plan SHALL create no messages or bot instances.

#### Scenario: An integration would require an unverified side effect

- **WHEN** a descriptor declares channels, an external address or an auxiliary body
- **THEN** initial application SHALL refuse before publishing anything.

### Requirement: Retain the validated client application interface

The initial planner SHALL check the complete ClientApplicationInterface
asset using the configuration module group and the stored panel grammar.

#### Scenario: Nested groups and panel definitions

- **WHEN** the stored layout has the measured areas, group and panel records, panel definitions and terminator
- **THEN** the plan SHALL retain the original compressed row for publication.

#### Scenario: A layout would lose a panel

- **WHEN** the role has a foreign owner, the data is truncated or has a suffix, or an unknown panel claims to be standard
- **THEN** the plan SHALL fail before publication.

### Requirement: Publish document-bound sequences

The first application planner SHALL bind sequence dimensions to declared
recorder attributes and create the main and boundary relations, service
type slots, record-set membership and XDTO blocks on both profiles.

#### Scenario: Sequence with a mapped dimension
- **GIVEN** a staged sequence with a document recorder and a compatible mapped attribute
- **WHEN** the initial generation is planned
- **THEN** both relations include the typed dimension and the native indexes, with the recorder represented in the document relationship cache

#### Scenario: Incompatible mapping or missing recorder
- **GIVEN** a sequence without documents or one whose dimension and mapped member types differ
- **WHEN** the initial generation is planned
- **THEN** planning fails before any publication

### Requirement: Publish measured empty-content filter criteria

The planner SHALL preserve the declared type pattern, standard commands
flag, virtual name, Manager and List type slots and localized presentation
order of each verified empty-content criterion on both supported profiles.

#### Scenario: Criterion bound to a document reference
- **GIVEN** a criterion with an empty content collection and a verified document reference
- **WHEN** a first application is planned
- **THEN** it contributes the reference pattern and virtual names without creating a business table

#### Scenario: Unmeasured content or duplicate generated identity
- **GIVEN** a criterion requiring an unrepresented index or aliasing an existing metadata identity
- **WHEN** a first application is planned
- **THEN** the entire plan is rejected before publication

### Requirement: Bind SQL Server first publication to the 8.3.27.2342 profile

The exact 8.3.27.2342 SQL Server profile SHALL admit the initial bootstrap
only with its own live IBVersion and configuration schema fingerprint.
This admission SHALL NOT enable general, dynamic, or existing structural
application. Reapplying an empty stage SHALL remain a read-only operation.

#### Scenario: An uninitialized SQL Server configuration

- **GIVEN** an exact 8.3.27.2342 target with a verified storage fingerprint
- **WHEN** a complete configuration is staged and the active inventory is empty
- **THEN** the same closed initial planner for the 8.3.27 storage family verifies all objects before publication
- **AND** a nonempty active inventory cannot use this capability for replacement.

### Requirement: Seed predefined WebSocket clients in the existing core table

First publication SHALL reserve the constants name for a nonempty
WebSocketClient collection. Only predefined clients SHALL receive
instances. New application tables and existing core rows SHALL remain
separate in the publication plan.

#### Scenario: A predefined and an ordinary client are declared

- **WHEN** the measured core relation is empty and the complete declared graph is valid
- **THEN** publication SHALL write the one typed instance with its metadata identity and connection settings under the same publication lock.
- **AND** it SHALL preserve the core relation and the ordinary descriptor.

#### Scenario: Existing state or an altered layout

- **WHEN** the target differs from the measured core table or already contains rows
- **THEN** publication SHALL refuse before mutation.
- **AND** metadata-only recovery SHALL reject a plan with core records.

### Requirement: Accounting register initial publication

The bootstrap planner SHALL publish the measured zero-extra-dimension chart, recorder and single balance resource graph as movement, balance, optional correspondence and option relations, preserving the native register service metadata.

#### Scenario: Publish register variants with their resolved chart and recorder
- **WHEN** both generated Coverage profiles supply supported accounting registers, charts, shared attributes and recorders
- **THEN** tables, named cache pairs, recorder links, XDTO blocks and totals splitting seed rows SHALL match the measured layout

#### Scenario: Reject unsupported accounting movement graphs
- **WHEN** the register lacks a recorder or its resource is a non-balance resource
- **THEN** the planner SHALL refuse before publication

### Requirement: Initial calculation register publication

The bootstrap planner SHALL bind supported calculation registers to their verified calculation charts and recorder and publish the corresponding measured relations and service metadata.

#### Scenario: Publish the recorder and calculation chart graph
- **WHEN** the generated Coverage configuration supplies the supported calculation registers with optional base periods
- **THEN** the calculation chart and register schemas, recorder links, named type pairs and XDTO types SHALL match the measured layouts

#### Scenario: Reject an incomplete or ambiguous calculation graph
- **WHEN** a calculation register has no recorder or contains a duplicate generated type identity
- **THEN** the planner SHALL refuse publication

### Requirement: Bind inline catalog commands to their owners

The initial publication planner SHALL verify the declared command class,
count, identity, and stored representation of a Catalog command against
the closed descriptor graph. It SHALL produce its registry record and
command properties without changing the owning physical relation.

#### Scenario: Catalog with an inline command

- **WHEN** an inline command references a standard group and picture
- **THEN** the command record is owned by the declaring catalog and its properties enter the command service
- **AND** identity aliases, malformed collection counts, unknown fields, or unbound references prevent publication.

#### Scenario: Inline commands share a property cache bucket

- **WHEN** a Catalog, a Document and an InformationRegister each declare a command in the same UUID hash bucket
- **THEN** the planner SHALL insert their properties in configuration owner traversal order after the common commands and groups, preserving command order within each owner
- **AND** the resulting property row SHALL use the native hash iteration order.

#### Scenario: A physical owner's command declares a module

- **WHEN** the staged CommandModule belongs to a verified inline Catalog or Document command
- **THEN** the planner SHALL validate its payload and retain the module without altering the command properties or physical schema
- **AND** it SHALL reject unbound owners, unsupported suffixes and invalid module payloads before publication.

### Requirement: Bind shared fields to initial exchange nodes

The initial exchange planner SHALL allocate each applicable common attribute
and its declared index exactly once, bind them to every applicable Node,
and generate matching XDTO properties and typed current-node defaults.

#### Scenario: Shared string on several exchange plans

- **WHEN** an ordinary automatic string attribute applies to several initial ExchangePlans
- **THEN** their node relations share its field number and store a typed empty string after all standard fields
- **AND** indexed fields reference the same declared ByField number and the node identity
- **AND** a data separator, an unrepresentable field or a duplicate property stops publication.

### Requirement: Initial Version8_1 predefined account

The bootstrap planner SHALL reproduce the legacy IsMetadata account relation and initialize the one measured flat predefined account from its verified value tree, preserving the descriptor-bound body.

#### Scenario: Publish the measured legacy account
- **WHEN** Version8_1 supplies one active, on-balance root account without extra dimensions, flags or order
- **THEN** its relation SHALL match the legacy schema, the first row SHALL use the item's reference, code, description and flags, and the predefined asset SHALL be retained

#### Scenario: Reject a mismatched or unsupported value tree
- **WHEN** the row shape, account graph, code or description width, update mode or owner compatibility is outside the verified layout
- **THEN** publication SHALL be refused before creating the table or seeding the account

### Requirement: Shared document journal fields

First publication SHALL bind journal common attributes to the existing document field and index numbers where available, allocating new numbers only for previously unbound entries. A journal field SHALL be nullable when at least one registered document lacks that common attribute.

#### Scenario: Share the automatically applied journal field
- **WHEN** the same common attribute applies to the journal and all registered documents
- **THEN** the journal SHALL reuse the document field and include its non-null type without changing the standard date ordering

#### Scenario: Explicit journal indexing
- **WHEN** an indexed common attribute applies only to the journal
- **THEN** the planner SHALL allocate the field and index once, use a nullable field, and compose the measured index according to the indexing mode

### Requirement: Initial managed journal list forms

The planner SHALL bind a managed journal form to its exact declaring class, name and owner before decoding the journal, verify the full descriptor and body, and retain the form asset.

#### Scenario: Publish the navigation list
- **WHEN** a navigation journal declares an unreferenced managed list form with its own complete bundle
- **THEN** its registry entry SHALL be under the declaring journal and the staged form bundle SHALL be retained unchanged

#### Scenario: Reject incomplete or foreign declarations
- **WHEN** the declaring class, owner, form descriptor or form bundle is invalid
- **THEN** the planner SHALL reject the staged graph before publishing any relation

### Requirement: Publish verified predefined characteristic chart records

First application on 8.3.27 and 8.5.1 SHALL verify a predefined asset
against its declaring chart before publishing it. The planner SHALL
preserve the chart's declared hierarchy and value domain.

#### Scenario: Apply a supported hierarchical chart twice
- **GIVEN** a hierarchical chart with predefined folders and a leaf whose type matches the declared bounded string or single catalog reference
- **WHEN** the configuration is applied to an empty base
- **THEN** the published chart and retained asset SHALL agree with the stored item identities, parents, folder flags, codes, descriptions and value types
- **AND** applying the same configuration again SHALL preserve the records and their versions without duplicates
- **AND** the chart initialization state SHALL be accessible under the same owner and report initialized

#### Scenario: The supplied tree conflicts with its chart
- **GIVEN** folders and reference leaves under a nonhierarchical chart with a bounded string type
- **WHEN** the planner cannot establish a verified representation for that combination
- **THEN** it SHALL refuse before writing any changes, preserving the incoming tree and owner declaration

#### Scenario: Reject missing ownership or incomplete data
- **GIVEN** an unbound or unknown asset, an incomplete tree or an ambiguous item identity
- **WHEN** first application is planned
- **THEN** the planner SHALL refuse before publishing the configuration or inserting any records
