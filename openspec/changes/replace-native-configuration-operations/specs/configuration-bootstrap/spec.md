## ADDED Requirements

### Requirement: Publish admitted ordinary initial common attributes

An ordinary first-publication plan SHALL verify the complete CommonAttribute
descriptor and content/use map in the held configuration graph. It SHALL allocate
each applicable shared field and measured index identity once and include its
typed physical fields and XDTO properties in the admitted owner family. It SHALL
not change existing incremental admission or infer a separator system schema.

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
an admitted Boolean Constant location and a closed registered content graph.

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
- **AND** populated pending-generation repair, register-backed stores and later structural changes remain outside this contract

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

#### Scenario: Unknown or pre-existing external data source state

- **WHEN** the stage has nested source objects, unrepresented auxiliary state, unmeasured metadata families or compatibility, or the target has any pre-existing external data source service state or parameter relation (including case variants)
- **THEN** the planner refuses before publication rather than interpreting or manufacturing connection state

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
- **GIVEN** an owned collection, unresolved form, storage or schema reference, or an aliased generated identity
- **WHEN** the initial descriptors are verified
- **THEN** the plan fails before publication
