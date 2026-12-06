## ADDED Requirements

### Requirement: An identity-preserving source rename retains the original native entry

Ordinary main Configuration source compilation SHALL distinguish a renamed
top-level descriptor with a verified retained UUID from an object deletion
and creation. The compiler SHALL bind original and edited descriptor paths
and the family, preserve unchanged mapped bodies and generations, compile
changed files against their original physical identities, and verify the
complete affected tree including obsolete paths before publishing a stage
or CF. A genuine addition or removal SHALL retain its own semantics.

#### Scenario: An existing role is renamed without changing its permissions

- **GIVEN** a base-bound source for a Role with a populated Rights body
- **WHEN** its descriptor and root membership name move, keeping its UUID
- **THEN** the produced stage SHALL retain the descriptor identity and exact unchanged Rights bytes
- **AND** the old source path SHALL not be exported and no deletion of the retained UUID SHALL be recorded
- **AND** active configuration and unrelated application state SHALL remain unchanged while staging

#### Scenario: An alleged move cannot be uniquely bound

- **GIVEN** conflicting descriptor identities or a mismatched native family
- **WHEN** source compilation attempts to bind the moved descriptor
- **THEN** it SHALL refuse before publishing rather than silently dropping, duplicating, or reassigning a body.

### Requirement: Configuration default role references remain coherent

Ordinary main Configuration source compilation SHALL preserve the ordered
default Role identities in the native reference list and its redundant
first-Role identity, resolving every reference against the unique declared
Role membership of the same edited tree. The source-stage compiler SHALL
support changes to the list, including clearing the list, without changing
unrelated stored properties. Unknown, duplicated or dangling identities and
unrecognized stored list envelopes SHALL be refused before publication.

#### Scenario: A source changes its ordered default roles

- **GIVEN** a measured Configuration property tuple and declared Role descriptors
- **WHEN** a source import adds, reorders or clears its default roles
- **THEN** both native fields SHALL represent the exact ordered source list
- **AND** all unrelated native properties SHALL retain their values
- **AND** this preparation SHALL NOT itself change active security assignments

#### Scenario: A default Role reference has no unique declared target

- **GIVEN** a duplicated role, a non-Role target or an absent root membership
- **WHEN** the edited default role list is compiled
- **THEN** compilation SHALL fail before publishing the prepared image

### Requirement: Existing Role lifecycle preserves membership and security state

The existing-publication planner SHALL support Role additions, removals,
renames, default reference changes, and addition or removal of their
optional Rights bodies. It SHALL distinguish an absent optional body with
no active version entry from a missing body whose active version is
declared; the latter is an invalid preimage. It SHALL derive the exact
native registry class and record transition for first and last Role class
membership, preserve unrelated record identities and application rows, and
apply the measured assigned-user and security-service transitions rather
than treating Role metadata as harmless opaque copy rows.

#### Scenario: A retained empty Role acquires a body

- **GIVEN** a declared active Role with no physical Rights body and no active body version
- **WHEN** a valid target-bound Rights body is staged for the retained owner
- **THEN** body classification SHALL bind its verified absence and effective target graph
- **AND** active publication SHALL use the corresponding native-measured body and security lifecycle

#### Scenario: The first Role is added or the last Role removed

- **GIVEN** a measured old registry and complete root membership, including a genuinely role-free generation or a generation with its last declared Role
- **WHEN** exclusive apply stages the first or last Role lifecycle
- **THEN** the active registry class inventory, kind ranks, records, default references and user security relations SHALL match the native transition
- **AND** unrelated records, rows, data and recovery SHALL be preserved on each supported backend and runtime

#### Scenario: A missing active Rights preimage was declared

- **GIVEN** the active versions inventory names a Rights body whose physical row is absent
- **WHEN** an edited Rights body is classified
- **THEN** the planner SHALL refuse this inconsistent preimage before publication

#### Scenario: A Role lifecycle has no assigned-user state

- **GIVEN** an exclusive publication with a complete valid Role, Rights and default-role graph, no distinct runtime or schema transition, and all four native user-security relations present and read empty under the backend lock
- **WHEN** the verified stage adds, removes, renames or changes an optional body or the default-role references
- **THEN** the planner SHALL publish the exact registry, descriptors, body and default membership, consuming only the proven deletion census and default-reference reason
- **AND** unrelated user-security, application and extension state SHALL remain unchanged; a missing or unread user relation is not an empty relation

#### Scenario: A Role lifecycle affects an unclassified user-security state

- **GIVEN** the stage otherwise satisfies the complete Role projection but its actual assigned-user or security relations require a transition not yet classified by that route
- **WHEN** the backend binds publication facts
- **THEN** it SHALL NOT treat this as a registry-only update or discard permissions or user records

#### Scenario: An assigned user's retained Role changes its Rights

- **GIVEN** the locked security relations contain assigned users and the complete staged graph retains the same Role identities, names, default references and body membership
- **WHEN** exclusive apply changes a retained valid Rights body without a separate security, extension or schema transition
- **THEN** the planner SHALL publish the measured Rights and registry changes without changing any user assignment or unrelated application data
- **AND** a normally authenticated synthetic user assigned to that Role SHALL observe the new effective permissions on each supported backend and profile; the inverse edit SHALL restore the prior permissions while preserving the same security records
- **AND** an unrecognized or changed security preimage SHALL cause refusal before publication

#### Scenario: An assigned user's retained Role acquires or loses its optional Rights body

- **GIVEN** a retained Role with unchanged UUID, name, descriptor, registry header, and default-role references, and a complete locked user-security census
- **WHEN** exclusive apply stages the verified addition or removal of its optional Rights body, with no other physical row membership change
- **THEN** publication SHALL consume only the exact typed body lifecycle and deletion census, without modifying user records, role assignments, or unrelated application data
- **AND** an ordinarily authenticated synthetic principal having a separate retained client-access Role SHALL observe the resulting catalog permissions; restoring the body SHALL restore the previous permissions on each supported backend and profile
- **AND** mixed Role membership, identity, default-reference, or unclassified security transitions SHALL still require their independent security admission

### Requirement: Shared root membership editing preserves unrelated registry records

The registry writer SHALL bind additions and removals of root leaf records to
the complete ordered old and effective Configuration membership. It SHALL
derive insertion positions and canonical class ranks from traversal, remove
a newly unused class only as a consequence of a verified record removal, and
preserve unrelated record bytes except for their remapped kind rank. A
malformed prior registry, missing identity, ambiguous descriptor or removed
record with descendants SHALL refuse. Family-specific application, resource
and security transitions SHALL retain their independent admission checks.

#### Scenario: Several first-use root classes are introduced and removed

- **GIVEN** a canonical registry whose ordered top-level identities match the stored Configuration descriptor
- **WHEN** a verified leaf membership edit inserts or removes whole classes
- **THEN** every record SHALL resolve to its intended class after first-use reindexing
- **AND** all unrelated records and their byte tails SHALL be preserved
- **AND** an unchanged membership SHALL preserve the original registry bytes

#### Scenario: An old class was already unreferenced

- **GIVEN** an old registry containing a stale class without a record
- **WHEN** a root leaf edit is proposed
- **THEN** the edit SHALL reject the old registry instead of silently repairing it

### Requirement: Retained registry-only root leaf changes use the ordinary publication

For a retained root descriptor whose complete old and staged layout is
verified to have no distinct runtime, security or storage transition, the
existing-generation apply planner SHALL use the source-bound registry
projection and complete ordinary service epoch. The root membership,
default Roles, application schema and data SHALL be preserved. Admission
SHALL require a conclusive harmless descriptor verdict and genuine locked
backend facts; unsupported body, security, registration, extension or
structural changes SHALL NOT use this route.

#### Scenario: A retained EventSubscription changes its event

- **GIVEN** an ordinary applied configuration with a verified subscription, declared source and handler
- **WHEN** an import changes its event without changing its identity, storage or body inventory
- **THEN** exclusive apply SHALL promote the exact staged generation, consume the stage, and preserve the unrelated registry and application data
- **AND** the configuration SHALL export and re-import without loss on each supported backend and profile

#### Scenario: SQL Server publishes a retained registry-only descriptor

- **GIVEN** an ordinary stage whose root-leaf projection agrees with the complete conclusive descriptor check and whose SQL profile has the measured existing-publication capability
- **WHEN** the exclusive SQL Server executor prepares the ordinary publication
- **THEN** it SHALL bind the complete physical preimage to its staged and replaced row censuses, revalidate configuration, schema, registration and extension state in its transaction, and compose the exact registry projection into the existing service epoch
- **AND** a changed preimage, distinct service obligation or unproved profile SHALL fail before the transaction changes the stored configuration

### Requirement: Ordinary registry-only membership changes publish the exact staged generation

The shared existing-generation planner SHALL admit root leaf additions and
removals only when the complete checked object delta and the source-bound
registry projection identify the same registry-only descriptors, the root
has no unrelated property change, and the exact physical addition/removal
and deletion inventories match those identities. Only the specifically
proved deletion marker may be resolved from the conservative checker.
Each executor SHALL require genuine locked ordinary-publication facts and
preserve application rows, schema, unrelated registry records and distinct
security, runtime and extension state.

#### Scenario: A registry-only leaf is added and removed

- **GIVEN** an ordinary applied configuration with a complete, consistent registry and version inventory
- **WHEN** an exclusive apply publishes a declared registry-only root leaf addition or removal
- **THEN** the active descriptors, ordered registry membership and cache generation SHALL correspond to the exact stage, with no remaining deletion marker
- **AND** an export, reverse import and apply SHALL preserve unrelated rows and schema and restore the original registry membership

#### Scenario: The membership change includes a different service obligation

- **GIVEN** a stage that also changes a Role, WebSocketClient runtime record, unrelated Configuration properties, or any unproved stored row
- **WHEN** the registry-only membership admission is evaluated
- **THEN** it SHALL NOT authorize this mixed transition or discard any unrelated checker reason

#### Scenario: A retained Style body names a removed StyleItem

- **GIVEN** a StyleItem change and a retained, unchanged Style body that references the existing item
- **WHEN** registry admission binds the old and effective descriptor inventories
- **THEN** the body SHALL validate against both complete typed StyleItem inventories
- **AND** a dangling or incompatible effective reference SHALL refuse before publication

### Requirement: Existing Style membership and optional typed body are published together

The shared registry projection SHALL distinguish a Style whose descriptor
is present with or without its optional typed style body. The before and
effective graph SHALL validate the complete physical/version census and
typed StyleItem dependencies. Root addition or removal SHALL bind its
descriptor and optional body to the exact registry member; a retained
body insertion or removal SHALL preserve the Style UUID and unrelated
registry records. No unrelated data, runtime or security obligation SHALL
be silently consumed by the Style route.

#### Scenario: A Style with a typed body is added and removed

- **GIVEN** an ordinary applied graph and a valid typed Style body
- **WHEN** its Style member is added or removed through a complete stage
- **THEN** apply SHALL promote or remove exactly the descriptor and
  versioned body and update the registry membership, leaving other
  service state, application rows and schema unchanged
- **AND** reverse import and repeated apply SHALL preserve the complete
  original logical registry and unrelated application state

#### Scenario: A retained Style gains or loses its optional body

- **GIVEN** a valid retained Style identity and an exact new optional-body
  census with the appropriate deletion marker and fresh generation
- **WHEN** the stage is published
- **THEN** the body addition or removal SHALL be applied without replacing
  the retained registry identity or any unrelated row
- **AND** an unresolved StyleItem reference, unknown auxiliary row or
  inconsistent owner/version/deletion census SHALL refuse before writing

#### Scenario: The first or last PaletteColor changes the version feature

- **GIVEN** a V76 configuration with a compatible, validated version service row
- **WHEN** a source membership edit introduces its first or removes its last PaletteColor
- **THEN** XML staging SHALL reconcile the palette feature in the version service row, preserving unrelated compatibility and feature identities
- **AND** apply SHALL resolve only the exact proven palette-related version-row change; stale feature membership or another feature change SHALL refuse before publication

### Requirement: A root registry projection is bound to the complete staged generation

The portable planner SHALL bind the exact active and effective logical row
inventories, ordered root membership, native version and deletion census,
and original registry to the backend snapshot. Each affected descriptor
SHALL round-trip its complete AST through the closed source compiler with
the actual stored layout and reference graph. An optional Role Rights body
SHALL agree with its physical and version census and resolve its targets in
that graph. WebSocketClient runtime records and Role security SHALL remain
explicit separate transitions; a registry-only result does not authorize
them. Non-membership Configuration property differences SHALL be reported
separately by comparing the stored root shell outside actual schema slots.

#### Scenario: A new predefined WebSocket client or Role is staged

- **GIVEN** a valid staged root member and complete version and descriptor inventories
- **WHEN** the registry projection is computed
- **THEN** its added record and class ranks SHALL match the native registry shape
- **AND** its runtime or security obligation SHALL remain explicit even if the remaining cache payloads do not change

#### Scenario: The removed Role had a default reference

- **GIVEN** a complete prepared removal whose descriptor and optional Rights row are both represented in `deleted` and the version delta
- **WHEN** the source-bound registry projection is computed
- **THEN** the prepared row removals SHALL bind the actual removed leaf identity and body
- **AND** the changed root default properties and security obligation SHALL remain separate from registry bytes
- **AND** the original physical snapshot SHALL remain unchanged by projection

#### Scenario: A stage conceals an unrelated change or missing versioned body

- **GIVEN** a changed unrelated stored row, missing versioned body, stale registry record or inconsistent deletion list
- **WHEN** the root membership projection is requested
- **THEN** it SHALL refuse before any publication rather than silently absorbing the change

### Requirement: Bind retained session parameter and document numerator edits to storage dependencies

Existing publication SHALL resolve typed SessionParameter.Type and
DocumentNumerator.NumberLength change reasons only through the complete
retained descriptor/registry transition and a bound storage-dependency
preimage. The first proven route retains the identity and named type
references and has no other metadata descriptor, allocation or service-cache
dependency on either changed leaf. The shared plan SHALL preserve all
application tables, data and unrelated cache payloads atomically on all
three backends. A changed dependent owner or an unclassified physical/cache
dependency requires its own typed transition; it SHALL NOT be ignored by
the copy-only classifier.

#### Scenario: Isolated retained property change

- **GIVEN** the active and edited descriptor graphs have the same complete membership and selected identities, unchanged stored type-reference census, and no dependent owner or service entry for the selected identities outside their registry records
- **WHEN** the staged source edits the session parameter's type or document numerator's number length and exclusive apply verifies the held backend facts
- **THEN** the planner SHALL publish the exact staged descriptors without creating, dropping, rewriting or reallocating application relations
- **AND** the inverse and repeat SHALL preserve every unrelated physical record and service payload

#### Scenario: Dependent owner or stale service preimage

- **GIVEN** a document, another metadata descriptor, a type-reference transition, an allocation or an additional service entry depends on the edited identity
- **WHEN** only the retained storage-neutral leaf publication is available
- **THEN** the planner SHALL refuse before changing the active configuration, application rows, schema or prepared stage

### Requirement: Retained root leaf edits preserve identity and typed default Role references

The existing-generation root registry projection SHALL distinguish retained
leaf descriptor changes, optional Rights body changes and actual root
membership. A retained leaf rename SHALL preserve UUID, parent, class,
flags and all unrelated registry records; the old complete record SHALL
match the verified stored descriptor. Optional Rights body changes SHALL
bind both physical and version presence against the retained Role and
validate all declared Rights bodies in both complete target graphs.
The exact ordered default Role UUID list and redundant first identity SHALL
be validated in each stored Configuration descriptor; default reference
changes SHALL be represented separately from unrelated root properties.
These source facts SHALL NOT be used as authorization to skip the separate
assigned-user or runtime transition.

#### Scenario: A retained Role gains or loses Rights without changing its descriptor

- **GIVEN** a retained declared Role and its exact old and new body/version census
- **WHEN** the staged optional Rights row is added or removed
- **THEN** the physical delta SHALL belong to that retained identity, not a root addition/removal
- **AND** the unchanged registry SHALL remain byte identical
- **AND** the old and new Role security obligations SHALL remain explicit

#### Scenario: A Role is renamed and the default Role list changes order

- **GIVEN** a retained role and earlier root default-role list
- **WHEN** its descriptor is renamed or the ordered defaults are edited
- **THEN** the registry edit SHALL change only the verified leaf header while preserving UUID/class/parent and neighbours
- **AND** the ordered default delta SHALL identify the exact old and new role UUIDs
- **AND** any unrelated root property difference SHALL remain independently visible

#### Scenario: A default reference is malformed or duplicated

- **GIVEN** a default-role list with an incorrect count, unknown reference envelope, duplicate or absent role, or a mismatched first identity
- **WHEN** the staged projection is requested
- **THEN** the planner SHALL refuse before writing any data

### Requirement: Publish existing CommonTemplate optional-body and membership changes

For a declared CommonTemplate whose storage codec is validated, the ordinary
existing publication SHALL bind the complete active and staged descriptor,
typed body, versions and deletion census to its root registry transition.
It SHALL preserve application schema and data and all unrelated service
payloads. CommonTemplate insertion and deletion SHALL create or remove the
exact owner and optional body identities, including the first or last class.
Body insertion or removal with unchanged descriptor membership SHALL retain
the registry. The same proof SHALL be used for File, PostgreSQL and MSSQL.

#### Scenario: Previously empty template receives its body

- **GIVEN** a valid applied CommonTemplate descriptor and no body
- **WHEN** a new versioned body of the declared type is imported and applied
- **THEN** only the proved body and service generation changes SHALL publish
- **AND** the complete registry, unrelated schema and application data SHALL remain unchanged
- **AND** a writer SHALL use the declared type and profile when the preceding physical body is genuinely absent, while an I/O, transport or corrupt-row error SHALL NOT be treated as absence.

#### Scenario: Replace an isolated cohort of existing root resource bodies

- **GIVEN** retained Style, CommonTemplate, CommonPicture, CommonModule or CommonForm descriptors, an unchanged owner and version-name census, and a stage that replaces only their existing typed bodies
- **WHEN** publication is planned from the exact active and staged inventories
- **THEN** the engine SHALL bind every replaced body to its declared root owner, validate its codec, and prove that the packed registry and unrelated service payloads remain unchanged
- **AND** every applicable CommonForm cache preimage SHALL be bound and preserved, without requiring removal of unrelated settled extension state solely for the body replacement
- **AND** unrelated changes SHALL follow their own fully bound publication route; an invalid body or inconsistent preimage SHALL refuse before publication.

#### Scenario: Edit retained root resource descriptors without membership changes

- **GIVEN** a closed retained root resource cohort, exact unchanged version-name census and new valid descriptor payloads
- **WHEN** the backend selects a publication plan for the ordinary change
- **THEN** it SHALL bind changed descriptors and resource bodies using their own typed registry lifecycle, not require a Catalog/Document Help asset route
- **AND** it SHALL preserve every unmodified resource identity, body, unrelated registry record and physical application table; a foreign or unproved staged change SHALL NOT be admitted by this hint alone.

#### Scenario: Remove the body or the complete template

- **GIVEN** a valid CommonTemplate member with a typed body and no unrelated dependency changes
- **WHEN** the optional body or owner is removed
- **THEN** the exact physical and version identities SHALL be removed
- **AND** the registry membership SHALL be updated only if the owner is removed
- **AND** the original owner and body SHALL be restorable by a reverse import

#### Scenario: Body is not bound to its declared codec

- **GIVEN** an added, changed or removed body with an unsupported type, wrong owner, malformed payload or inconsistent version
- **WHEN** the complete lifecycle projection is requested
- **THEN** publication SHALL refuse before any active data is modified

#### Scenario: Whole source import omits retained resource bodies

- **GIVEN** a whole XML source tree retains a Style, CommonTemplate, CommonPicture, CommonModule or separately owned Template descriptor but omits its entire optional asset
- **WHEN** the import binds the old exported descriptor, its exact identity, declared Template type and (for an owned Template) declaring owner, and proves the absence of replacement files or residual body companions
- **THEN** staging SHALL remove only the corresponding physical body and version entry, preserve the descriptor and owner, and pass the complete source readback guard
- **AND** an unbound identity, a differently typed or partially supplied asset, or a conflicting version removal SHALL NOT authorize body deletion.

### Requirement: Publish existing CommonPicture optional-body and membership changes

The ordinary main publication SHALL bind a CommonPicture descriptor,
its exact optional picture asset, complete versions and deletion census
to the shared root registry. It SHALL validate the declared picture
envelope and preserve unrelated table definitions and data. The first
or last member of this family SHALL update registry classes consistently;
changing only its body SHALL not change registry membership. The same
proof SHALL drive File, PostgreSQL and MSSQL publication.

#### Scenario: Attach or remove a picture without changing its descriptor

- **GIVEN** a declared CommonPicture and a known active or newly staged native picture asset
- **WHEN** its exact optional body is added or removed
- **THEN** only the verified body and ordinary publication generations SHALL change
- **AND** unrelated data, schema and registry SHALL remain unchanged

#### Scenario: First or last CommonPicture is changed

- **GIVEN** an applied configuration and a valid CommonPicture membership delta
- **WHEN** the descriptor and optional body are added or removed
- **THEN** the exact root registry and physical/version inventory SHALL change together
- **AND** reverse import SHALL restore the original structure and picture payload

#### Scenario: Malformed or unbound picture

- **GIVEN** a picture whose version, owner, suffix or payload framing is invalid
- **WHEN** the publication is planned
- **THEN** the invalid transition SHALL be refused before writing active data

### Requirement: Publish an existing CommonModule lifecycle without native apply

The ordinary main publication SHALL bind the complete CommonModule
descriptor and its optional typed module body to their source version
identities and exact root registry membership. It SHALL distinguish a
body-only change from the first or last member of the class, preserve
unrelated service rows and application data, and use the same proven
transition for all three backend executors. A module body with code or
protected content SHALL be validated by the existing module codec and
published without rewriting its bytes.

#### Scenario: CommonModule membership and body are changed

- **GIVEN** an applied configuration with or without the declared module
- **WHEN** an ordinary stage adds or removes its descriptor or module body
- **THEN** the exact descriptor, body, versions and registry membership SHALL change together
- **AND** unrelated tables and data SHALL remain unchanged
- **AND** reverse import and repeated apply SHALL remain valid

#### Scenario: Restore the body of a retained empty CommonModule

- **GIVEN** a retained declared CommonModule with no physical body and no active body version, and a valid source module body
- **WHEN** source import prepares the body addition against the verified prior snapshot
- **THEN** the new physical part SHALL use the measured initial body attributes instead of requiring a nonexistent Config row, while the descriptor still requires its exact prior row
- **AND** an existing body SHALL inherit its previous attributes, and an inconsistent physical/version census or failed read SHALL refuse rather than manufacture absence.

#### Scenario: The declared module body cannot be validated

- **GIVEN** a module with an invalid payload, suffix, ownership or version census
- **WHEN** the ordinary lifecycle is planned
- **THEN** the transition SHALL fail before changing active data

### Requirement: Publish owned Template lifecycles from their retained owner graph

An ordinary publication SHALL reconcile a separately stored Template with its
declared retained owner, its typed optional body, and exact version census.
The ordered owner subtree and first-use class ordering in the registry SHALL
remain valid. A Report's changed MainDataCompositionSchema SHALL reference a
declared DataCompositionSchema template with a validated body, and the
corresponding owner HelpProps reference SHALL be reconciled in the same
publication. Unrelated descriptor, cache, application and security state SHALL
be preserved. Any unproved owner change, missing body or mismatched prior
registry or property reference SHALL refuse before publication.

#### Scenario: Report acquires and removes a main data composition schema

- **GIVEN** an applied Report and a valid source-owned composition schema
- **WHEN** the ordinary stage adds the template and sets the main schema reference
- **THEN** its descriptor, body, registry record and owner property SHALL publish atomically
- **AND** clearing the reference and removing the template SHALL preserve unrelated state

#### Scenario: Main schema reference does not bind the staged template

- **GIVEN** an unknown, wrong-kind or missing-body main schema reference
- **WHEN** the ordinary publication is planned
- **THEN** it SHALL refuse without changing the active generation

### Requirement: Publish Catalog and Document owned Template generations

Initial and ordinary publication SHALL bind a Catalog or Document's
complete declared Template inventory, optional typed resource bodies and
ordered registry records through the shared owned-Template mechanism.
Applying only those members SHALL keep the owner's physical schema,
application records, generated identity and unrelated member collections
unchanged. The same source-bound proof SHALL support File, PostgreSQL and
MSSQL. Unknown ownership, invalid bodies, or unrelated owner changes SHALL
be refused before publication.

#### Scenario: A physical owner includes a Template at first publication

- **GIVEN** a valid first stage with Catalog and Document Template descriptors
- **WHEN** configuration is applied without the native platform
- **THEN** the owner tables, complete registry, template descriptors and bodies SHALL publish together

#### Scenario: Retained physical owners add or remove Templates

- **GIVEN** existing applied Catalog and Document objects
- **WHEN** an ordinary stage adds or removes declared templates or their optional bodies
- **THEN** the registry and physical version census SHALL match the new source
- **AND** all application data and unrelated service payloads SHALL be preserved
- **AND** a reverse publication and repeat apply SHALL remain valid

### Requirement: Publish the first attribute class without native apply

The shared S1 registry writer SHALL support adding the first own attribute
of a catalog or document when its class is absent from the active registry
and the existing child placement rules determine its position. It SHALL
derive the resulting class list from first use in the complete registry
traversal, remap every affected record kind, and preserve all other record
bytes. It SHALL NOT append a class while leaving later record kinds stale.
It SHALL reject ambiguous child placement, invalid class bindings and
unreferenced class entries before returning a publication plan.

#### Scenario: The first catalog attribute precedes a later root family

- **GIVEN** a valid registry with an empty catalog and a later document
- **WHEN** the first catalog attribute is added by the typed S1 decision
- **THEN** its class appears at first use in traversal order
- **AND** the later document record still resolves to its original class
- **AND** every unrelated name, synonym, flag and parent remains unchanged

#### Scenario: No new class is required

- **GIVEN** the attribute class already exists in the registry
- **WHEN** S1 adds an attribute using existing anchors
- **THEN** the existing class list and unrelated record bytes remain intact

#### Scenario: Placement cannot be established

- **GIVEN** an owner has child groups but their ordering with the new class
  cannot be established by the measured placement rules
- **WHEN** its first attribute is planned
- **THEN** the writer refuses before producing mutations
- **AND** it does not invent an order or invoke native tools

### Requirement: Schema-owned Template membership for reference families

The autonomous publication engine SHALL bind separately stored Template
members for every reference owner whose declared metadata schema has a
Template collection. Adding, removing, or changing an ordinary Template
descriptor or optional body SHALL preserve all other owner collections,
table definitions, application records and unrelated service rows. The
engine SHALL preserve the exact native registry class and ordered
direct-member identities, refusing an incomplete or unrelated change before
publication.

#### Scenario: Template membership changes on a retained reference owner

- **GIVEN** an exact supported reference owner with its existing inline children and physical relations
- **WHEN** a typed ordinary Template descriptor or optional body is added, removed or restored
- **THEN** first publication and the retained-owner projection agree on registry membership without changing any physical schema or unrelated service facts
- **AND** a malformed body, unbound owner identity or changed unrelated collection is refused.

#### Scenario: Ordinary exchange-plan nodes are not configuration registrations

- **GIVEN** the complete retained descriptor graph contains only non-distributed ExchangePlans, its Node allocations match the DBNames census, and both native configuration-registration relations are absent in the locked backend inventory
- **WHEN** an otherwise verified ordinary Template membership or body transition is published
- **THEN** the engine SHALL preserve the existing node data and publish the Template registry changes without synthesizing configuration registrations
- **AND** any distributed plan, mismatched allocation or present or unverified configuration-registration relation SHALL require the separate registration transition before publication.

#### Scenario: Ordinary root-leaf edits preserve non-distributed nodes

- **GIVEN** a retained root-leaf or CommonForm transition and a complete non-distributed ExchangePlan census whose allocated Node relations match DBNames
- **WHEN** the backend proves both configuration-registration relations absent under its publication lock
- **THEN** the engine SHALL publish the verified root-leaf registry/cache transition without modifying Node data or introducing a registration relation
- **AND** a distributed plan or unbound physical registration state SHALL require its own registration transition before publication.

#### Scenario: Retained distributed plan with only its current node

- **GIVEN** the complete active and effective ExchangePlan descriptor sets are identical, the allocated Node and singleton change-register layout matches DBNames, NamesTables, DBSchema and the locked physical table inventory
- **AND** every distributed plan has exactly its descriptor-bound current node (not marked for deletion), no remote nodes, and both physical configuration-registration relations are empty
- **WHEN** a typed retained registry, managed-resource or proved descriptor-only display transition is published
- **THEN** the engine SHALL prove the empty change-registration transition and leave the node tables and both registration relations untouched
- **AND** a remote node, stale own-node marker, inconsistent allocation, incomplete relation pair or nonempty registration state SHALL require a separately bound row transition before this admission.

#### Scenario: Retained distributed plans have remote nodes and existing registrations

- **GIVEN** an otherwise admitted retained configuration transition, the complete allocated Node census, and the two measured configuration-registration relations with their complete row preimages
- **AND** each registration row references an existing node and each historical file-list entry references its exact registration identity
- **WHEN** a staged or removed storage name belongs to a registered object (including a historical file-list alias), or a newly admitted descriptor requires registration
- **THEN** the engine SHALL reset the affected message numbers, insert missing eligible remote-node/object pairs with unique registration identities, and append only measured newly gained or removed body names without reordering historical file keys
- **AND** it SHALL preserve the current nodes, unrelated rows and file-list keys, and the complete previously admitted configuration, schema and cache decision
- **AND** File, PostgreSQL and SQL Server SHALL bind the exact preimage and postimage in the same publication lock/transaction, including rollback or recovery of both registration relations; ambiguous identity, marked remote-node eligibility, an orphan file row or drift SHALL refuse before publication.

#### Scenario: Retained descriptive metadata with distributed registration

- **GIVEN** a complete ordinary staged metadata display edit whose changed descriptor bytes are proved to contain only the admitted presentation fields, with unchanged physical schema, registry membership, optional bodies and security semantics
- **WHEN** a distributed ExchangePlan exists, including a base with populated application or user tables
- **THEN** the engine SHALL compose the same descriptor and synonym decision with the separately bound empty or live configuration-registration decision, without modifying user assignments, rights bodies, application rows or Node rows
- **AND** the complete active mandatory Registry identity, parent, class, name and old synonyms SHALL match the schema-owned descriptor graph; missing, duplicate or stale mandatory entries SHALL refuse, rather than silently omitting a required synonym rewrite
- **AND** File, PostgreSQL and SQL Server SHALL refuse any unproved storage change, changed body, deletion, stale physical census, incomplete configuration-registration relation pair or unsupported registration eligibility before publishing this composition.

### Requirement: Reconcile retained CommonForm generations

The autonomous publication engine SHALL reconcile CommonForm membership,
retained descriptors, validated ordinary or managed form bodies, and the
complete versions census. The active registry, form-type properties and
localized presentation caches SHALL be reconciled from the closed active
and effective descriptor graphs in the same atomic publication on File,
PostgreSQL and MSSQL. The transition SHALL preserve unrelated metadata,
application data and physical schema, including other owners' cache entries.
It SHALL verify cache preimages, membership and asset ownership before
publication, and SHALL NOT regenerate unrelated state or invoke native
configuration operations.

#### Scenario: Add or remove managed and ordinary CommonForm members

- **GIVEN** an applied configuration with existing root objects and valid CommonForm descriptors with their declared assets
- **WHEN** an ordinary stage adds, changes or removes CommonForm members, bodies or localized presentations
- **THEN** the exact registry, owned asset census, form-type properties and presentation entries change together
- **AND** reversing the stage restores the preceding logical configuration and unrelated physical data
- **AND** a no-stage repeat remains unchanged.

#### Scenario: CommonForm cache or asset preimage is inconsistent

- **GIVEN** a duplicated, unbound or inconsistent prior CommonForm cache entry, a foreign or invalid body, or a descriptor change not represented by the service contract
- **WHEN** publication is planned
- **THEN** it SHALL refuse before changing the active configuration or its stage.

#### Scenario: Replace only a retained CommonForm body

- **GIVEN** an applied managed CommonForm, unchanged descriptor/membership, and a staged valid replacement of its existing body
- **WHEN** publication is planned against the exact locked active and staged inventories
- **THEN** the engine SHALL bind the previously published body, the exact parent-specific Form registry records, form-type properties and presentation keys, including absence in inapplicable sections
- **AND** it SHALL preserve the existing packed registry and representation caches, without requiring removal of settled unrelated extensions solely for the body replacement
- **AND** a stale selected preimage SHALL refuse before a configuration mutation.

### Requirement: Reconcile retained FunctionalOption Content and its inverse cache

The ordinary exclusive publication engine SHALL bind a retained
FunctionalOption's complete previous and effective descriptor to the declared
metadata graph and physical version inventory. A Content-only transition
SHALL preserve the option identity, Boolean Location, PrivilegedGetMode and
every other descriptor field. The engine SHALL derive the complete previous
and next inverse visibility cache from all declared options and the actual
registry class/preorder identities, preserving unchanged cache payloads and
publishing changes atomically with the service epoch.

#### Scenario: Change retained option references, including removed CommonForm

- **GIVEN** an applied configuration with a retained FunctionalOption and complete, bound referenced metadata and service cache
- **WHEN** an ordinary stage replaces its Content list, including simultaneous typed CommonForm removal/addition as applicable
- **THEN** the engine SHALL resolve every previous and effective reference to its declared identity, preserve all non-Content fields and unrelated rows, and produce the exact measured inverse cache from the active/effective registries
- **AND** the existing CommonForm registry, presentation, HelpProps, complete backend preimage and application-data publication proofs SHALL remain mandatory
- **AND** a no-stage repeat SHALL be unchanged on File, PostgreSQL and MSSQL for both exact supported profiles.

#### Scenario: Unbound references or inconsistent previous cache

- **GIVEN** an unbound or stale reference, duplicate target identity, inconsistent prior cache or another unmeasured FunctionalOption field change
- **WHEN** the engine attempts the retained Content-only publication
- **THEN** it SHALL refuse before mutating the active configuration, stage or service rows
- **AND** membership, Location migration, dynamic publication and other mixed transitions SHALL require their own typed proof, not an implicit Content-only admission.

### Requirement: Reconcile FunctionalOption membership and unchanged Boolean stores

The ordinary exclusive publication engine SHALL prove every affected option's
prior and effective Location against the closed metadata graph, existing
DBNames allocation, published schema and locked physical Boolean store
definition when admitting added/removed options or changed Location slots.
The transition SHALL preserve every other retained field except an exactly
admitted Content change, all existing application relations and values, and
all unrelated service rows. It SHALL NOT copy, reset or migrate the Boolean
store data merely because an option changes Location.

#### Scenario: Add/remove options or change their Location

- **GIVEN** applied metadata with exact existing Boolean Constant or InformationRegister resource definitions and complete physical and service preimages
- **WHEN** a closed stage changes option membership or a retained option's Location, optionally with an admitted Content change
- **THEN** the engine SHALL verify old/effective store identities and exact physical definitions, publish the option descriptor, SI and complete inverse cache atomically, and preserve every existing application value and unrelated record
- **AND** inverse and no-stage repeat SHALL be proved on all three backends and both exact platform profiles.

#### Scenario: A store or removed option is not completely bound

- **GIVEN** a stale removed-option reference, changed/non-Boolean store, inconsistent allocation, absent/wrong physical table, cache drift or an unrelated unclassified property change
- **WHEN** membership or Location publication is attempted
- **THEN** the engine SHALL refuse before mutation and SHALL NOT relax the Content-only, registration, extension or transaction guards.

### Requirement: Preserve measured FunctionalOption programmatic locations and order

The autonomous initial and retained option publication SHALL bind the
measured exact Location type and owner. Boolean Constant,
InformationRegister.Resource and direct Catalog.Attribute may participate
in visibility Content; measured scalar programmatic string, datetime,
numeric and EnumRef locations SHALL be supported for empty Content without
coercing their stored application values. Retained property or order changes
SHALL preserve every unrelated record and physical relation.

#### Scenario: Change privilege or reorder the option cohort

- **GIVEN** a complete previous/effective metadata and SI registry inventory with retained options of the same identities
- **WHEN** the stage changes their exact PrivilegedGetMode slot or permutes their root-family order
- **THEN** the engine SHALL preserve all unrelated descriptor and SI record bytes, apply the exact ordered option cohort and complete inverse-cache transition, and retain the held backend preimages
- **AND** no unrelated user/security or application data change SHALL be admitted by this scope.

#### Scenario: A programmatic option refers to an existing measured non-Boolean store

- **GIVEN** a declared exact scalar programmatic location in Constant, InformationRegister.Resource or direct Catalog.Attribute with empty Content
- **WHEN** initial or retained publication validates the option and its physical type
- **THEN** it SHALL bind the actual stored field and preserve retained application values without adding a FunctionalOption-specific physical relation
- **AND** an unmeasured store/member family, ambiguous binding, non-Boolean visibility Content, or unset/disabled location SHALL NOT be implicitly admitted.

### Requirement: Reconcile existing ScheduledJob definitions and runtime instances

The autonomous configuration publication engine SHALL bind the complete
retained ScheduledJob descriptor and the physical job relation and record
census under the backend's publication lock. It SHALL preserve existing
runtime settings independently from changed metadata defaults, and the
measured native predefined-instance lifecycle SHALL be published atomically
with the configuration and service projections on File, PostgreSQL and MSSQL
on both supported exact profiles. It SHALL NOT replace unrelated runtime data
with newly generated first-publication rows.

#### Scenario: Retained job metadata changes without Predefined membership change

- **GIVEN** a previously published ScheduledJob with a retained identity and existing runtime rows
- **WHEN** its metadata description, key or retry defaults change while Predefined membership remains unchanged
- **THEN** the engine SHALL preserve the runtime instance identity, user-visible instance values and complete logical schedule, and publish the validated descriptor/cache delta atomically
- **AND** an unexplained or stale runtime preimage SHALL be identified before mutation.

#### Scenario: Toggle predefined instance membership

- **GIVEN** an existing ScheduledJob relation and its exact native-defined runtime record identities
- **WHEN** a valid stage changes the Predefined flag
- **THEN** the engine SHALL insert or remove the designated predefined instance according to the measured native behavior, using the verified typed schema and publication-scoped identity generation
- **AND** it SHALL preserve unrelated user-created/runtime records, verify the complete postimage and leave a no-stage repeat unchanged.

#### Scenario: Unsupported or corrupt runtime schedule state

- **GIVEN** a malformed stored descriptor, ambiguous record identity or inconsistent runtime relation/schema preimage
- **WHEN** a job lifecycle is planned
- **THEN** the engine SHALL fail before publication and preserve the original active, staged and runtime state.

### Requirement: Preserve exact retained owned Form Help during role transitions

The engine SHALL compose an otherwise admitted retained managed Form
transition with its exact unchanged declared Help asset, version and
default-language property-0 cache preimage. It SHALL not interpret this
as permission to add, delete or replace an unrelated Help resource.

#### Scenario: Retained Form remains documented while its role changes

- **GIVEN** a retained managed Form with an exact valid declared default-language Help asset and its canonical property-0 entry
- **WHEN** an admitted role or descriptor edit retains the identical Help bytes and nonnil version
- **THEN** the engine SHALL preserve that asset and property while reconciling only the measured role/presentation entries
- **AND** removing the role SHALL retain the Help-only entry and unrelated data.

#### Scenario: Help preimage or asset differs

- **GIVEN** a missing, malformed, unbound or changed Help asset, mismatched version, stale property-0 URL or unrelated deletion
- **WHEN** the retained Form transition is planned
- **THEN** it SHALL refuse composition before publication.
