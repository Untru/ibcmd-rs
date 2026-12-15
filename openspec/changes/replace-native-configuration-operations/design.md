# Design: configuration operations without native executables

## Plan and backend boundary

Keep metadata, schema and publication semantics separate from physical writes.
Reuse the measured MSSQL apply/check, service-cache and restructuring rules;
do not translate T-SQL strings into a File or PostgreSQL implementation.
The eventual shared plan must bind its source configuration, staging,
service data and structural operations to the snapshot each executor locks.
File publishes one verified file generation; SQL backends publish one checked
transaction. Both must preserve recovery information and reject stale plans.

`docs/apply/native-dependency-audit.md` records current behavior. An existing
claim of measured MSSQL support is not evidence for a corresponding File/PG
operation. Native measurements may be read as references, but no candidate
operation may use the native executable to implement its result.

## Existing seams to reuse

- `ibcmd-restructure::{brace,names,schema,descriptor}` already owns portable
  storage models and descriptor rules. Keep those rules and the schema-owned
  asset/slot registries authoritative; do not copy parsers into each backend.
- `ibcmd-config-apply` has measured versions, removal, service-cache and
  registration semantics. Its current `GateInput` still requests a `SqlClient`,
  and `StructurePhase` carries T-SQL. Extract judgment over a typed snapshot
  and typed schema/service changes before attaching a File/PG executor. A
  pretend SQL client answering selected strings is not a File adapter.
- Preserve `RowMeta`'s explicit part/header/digest preconditions when moving
  them into that snapshot, and define backend timestamp representation rather
  than assuming SQL text timestamps equal File record bytes.
- The MSSQL first-load baseline has no active `versions` row. Represent that
  as an uninitialized configuration requiring bootstrap of service state and
  schema; do not invent an active generation to satisfy the existing planner.
- PostgreSQL already has the in-process protocol client and transaction/COPY
  support. Reuse transport, but render its statements from typed changes;
  bracket quoting, T-SQL scripts and SQL Server's service-table statements
  cannot be passed through unchanged.

The first File primitive handles only the existing CONFIG-family record
layout. General table/schema mutations must later join the same private
generation and its final verification; publishing them in separate calls
would reintroduce the mixed-generation failure this increment removes.

## First increment: one File publication for multiple tables

Extend `WriteSession` with `replace_tables` and `replace_tables_guarded`.
Each request names a CONFIG-family table and its complete replacement rows.
Requests are ordered; duplicate, missing, unsupported or empty table sets
are refused. No count or byte-size limit is added.

The session retains its existing descriptor lock and filesystem identity
checks. It validates all target names, copies the database once, inventories
every original page owner, and writes the targets into that private copy.
Every written page must belong to its target or be newly appended; ownership
must also stay disjoint between two requested tables. After the final write,
read all requested tables and indexes back, and compare every original page
outside the union of written pages byte for byte.

Only after complete verification prepare one backup of the pre-batch database
and run the final caller/identity/permission checks. Publish through the
existing database-first rename protocol. Reports retain input order and
share the before/final page counts and the one backup path. Existing
single-table calls delegate to a one-request batch, including their guards.

This primitive changes storage only; it does not infer an apply plan, clear
arbitrary pending generations, rebuild schemas or claim usable application
metadata merely because rows can be written.

## Alternatives

- Reopening the database and replacing tables one at a time exposes mixed
  generations, overwrites the recovery generation and permits readers
  between writes. It cannot implement one apply and is rejected.
- Merely copying CONFIGSAVE into CONFIG omits schemas, registration state,
  service caches and pending generation handling. It is not an apply.
- Removing admission guards or invoking a native fallback would make some
  commands appear successful without meeting the independence requirement.
- Rebuilding the MSSQL implementation from scratch discards existing measured
  behavior; extract common semantics only with tests preserving that behavior.

## Risks and evidence

The second target may fail after the first was written into the work copy;
the original and existing backup must still be unchanged. Two growing
tables must not share newly allocated pages. The final publication check
must reject the whole batch. Existing Windows identity/DACL and Unix lock,
mode and ownership tests must remain green on the single-table wrapper.
The primitive is tested on the repository's synthetic file fixtures and
does not require any installed platform executable.

## Initial common forms

The registry walk validates each form descriptor before collecting any
body. The asset registry resolves the body suffix and the shared form
schema accounts for the records of an admitted bundle. The initial planner
preserves the original bytes. Re-encoding an exported form would discard
physical information that XML cannot express. Help and localized
presentations use the same ordering as the other initial owners. The
Windows default-button fixture supplies an independent cache comparison.

### Reimport with an existing generation

Keep strict snapshot, dynamic, selected and SQL Server admission separate.
For portable File and PostgreSQL publication, bind active and staged ordinary
inventories, an explicit empty deletion list and each stored physical part.
Only storage clocks may change. No comparison based on exported XML,
object names or generation alone is sufficient. Preserve environment,
registration, schema and publication binding checks. Publish through the
existing atomic writer, consume the stage, and retain the ordinary
generation while following the existing mobile service epoch transition.

On SQL Server 8.5.1.1529 an unchanged reimport instead stages only root,
version and versions. Permit this on the existing ordinary module route
after its shared semantic verdict and registration checks, with a new
generation and three new nonzero service stamps. Preserve the exact ordered
non-service inventory and stamps, root and version parts and flags.
Do not admit the reused generation or mix this with other transitions.

### Common spreadsheet body validation (#817)

Use the existing strict MOXCEL reader for the owner's declared body suffix.
Share the reader below the compiler and restructure engine so that XML and CF
use the same grammar. Preserve bounded standalone and compatible decode APIs.
Validate the complete compressed storage stream in the source publication
path. Retain the common resource descriptor, registry order and service
invariants. A module edit may advance the generation but must
preserve both template version entries and all parts of its descriptor and
body. Scalar template edits keep their existing admission boundary.
No schema change or extra table is associated with a spreadsheet.

### Earlier spreadsheet records retained from CF

The legacy font and merge corpora for both platform dialects contain
revision-6 MOXCEL streams. The binary header agrees with the root revision.
They have the short language record, a revision-2 print record, and end
after the mask table. Require these boundaries together. Do not relax the
standalone compiler's revision-12 contract or infer a layout by dropping a
damaged trailer.

### First publication of common data composition schemas (#817)

Share the existing length-table parser with the compiler. Validate the entire
DEFLATE stream, the ordered SchemaFile, Settings and terminal SchemaFile roles,
and the correspondence between direct settings variants and their documents.
Keep the source compatibility decoder separate. Publish the original bytes
under the exact declared template owner. No new service rows or SQL structures
are inferred. This path does not add style resolution, report-owned templates,
standalone appearance documents or updates of existing schemas.
Root variants require a name and bind external settings in order. Variants
in a nested schema keep their settings inline and consume no external
document. The terminal area-template reader checks
the completeness of the appearance references before publication.

### Graphical schemas and absent template bodies (#817)

Use the existing template type domain and the same declared owner as the
writer. The common registry records the descriptor even when the source
has no body. An unsupported present body still requires its own codec.
A compressed graphical schema contains a scheme, a counted set of drawings
and an item counter. Check these structures and embedded pictures before
publication. Reuse the stored bytes, including the original compressed
picture data. Re-encoding from XML would lose storage details. Shape
decorations are independent of business process route points. No route
tables or database columns are created by this change.

## Initial Role descriptor and rights

The measured configuration retains a scaffold Role. Adding an ordinary
Role changes the registry, while adding its optional rights body leaves
the matched service rows unchanged. The first-application measurements
on 8.3.27.2214 and 8.5.1.1529 are recorded in commit 7ea574024. The
first/last registry comparison in d8964cb1d clarifies the scaffold.

Reconstruct the full descriptor graph before checking the staged body.
XML export can omit defaults or unresolved legacy references, so a
successful export alone cannot justify publishing permissions. The
compiler and planner share the native body grammar. The planner also
resolves object and field owners, validates reference families, right
identifiers, conditions and templates, and preserves the original bytes.
It does not execute queries or change user membership. Extension-specific
flags and unresolved identities fail before publication. Replacing
existing permissions and changing default-role assignments remain
separate operations.

## Initial event subscriptions

The measured registry-only controls in revision 9bcbfeee0 cover descriptor
publication on both profiles. Use the closed source inventory and the existing
strict descriptor round trip for event subscriptions. An event name alone
does not establish that its source family supports it. Match concrete
generated types to their staged owners, check the event pairing and require
the handler module asset. Reject type sets, unresolved owners, malformed
handlers and additional assets before constructing a plan. The check binds
the stored handler reference. Runtime invocation and signature validation
are outside metadata publication.

## Information register command publication

The register controls in a62198267 and the same-bucket command-group
measurements in 241d8b8f9 place owned commands after groups in the property
map. Registry order instead follows the individual owner. Keep command
facts apart from register members and reuse the existing checked command
codec. Treating the command as a member would create a spurious physical
field. Dropping it would leave the registry and the property map incomplete.
Command modules remain subject to the separate asset ownership check.

### Initial functional option stored in an information register

Use the UUID of the verified resource and the physical type expansion used by
the initial register table writer. Accept only a unique single Boolean field.
No new relation, column, or row is allocated by the location. The existing
registered content check and activation protocol apply unchanged.

## First publication of physical owners with managed forms

Reuse the owner and service measurements from a7160a594, including the ten
role cases and the collisions between roles. Read form IDs through the same
complete collection census as the inline physical members. Keep the ordered
declarations for registry and property generation. Rebuild each stored
form descriptor through the closed compiler and require the exact parsed
tree, then verify the separate managed bundle through the common form reader.
Only this initial plan accounts for the consumed collection in the physical
builder. An incremental create must still reject undeclared side effects.

## Deferred catalog indexes during first publication

Use the initial schema observations from e4993b1ea and 6a32f9414. Check
the complete AdditionalIndexes body against the parent UUID, the schema
field vocabulary and the current physical allocation. Preserve declaration
order and attach the native logical index property to that table only.
Exclude the verified deferred set when deriving immediate indexes. An
unresolved or malformed declaration invalidates the plan before execution.

## Initial Style descriptor and optional body

Matched, independently applied native Style controls retain the same
physical schema, DBNames and other service rows as their non-Style
controls. The registry contains the complete verified Style descriptor;
its optional separately stored body does not contribute another record.
The shared compiler-families body admission validates complete counted
items, every typed value shape and reference ownership against the closed
StyleItem inventory. It preserves original row bytes, rather than relying
on the tolerant XML exporter to establish absence of data loss. Named
schema facts separate the 27/85 revisions, including the 8.5 brand trailer
and palette color. Native 8.5 uses its own revision even with 8.3
configuration compatibility. The base-free XML packer makes that choice
from the declared source dialect, not optional brand presence. Full
XML/CF/EDT round-tripping of every style value spelling is separate from
first-application admission of an existing staged native body.

## Plain report and data processor generation

Reconstruct the complete root descriptors before accepting generated
Object and Manager pairs. Use the same section builder with and without
physical owners. Include the localized presentation and explanation in
the ordered cache. A missing referenced form or composition template
must never be replaced by a nil value. Nested declarations, modules
and section-specific generated types require separate evidence.

The earlier measurements in #821 are the source for these service-cache
phases. See the [composition receipt](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/initial-nonpersistent-composed-20261203.md)
and [phase ordering](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/crates/ibcmd-schema/src/initial_cache_phases.rs).
TypeIndex visits reports and processors between ordinary tables and
registers. Exchange plans follow constants. HelpProps visits processors
before reports and defers reference-only enumerations until after common
forms. Those orders feed the GUID map. Its serialized order is different.
Registry text comes from the stored header to retain multiline synonyms.
The initial graph has all root owners for ordering explanations, including
catalogs and documents. Incremental edits retain their existing refusal.
The historical measurements include additional families and layouts
outside this change. They are not a new replay of this implementation.

### Data processor tabular sections (#1138)

Use the descriptor's declared collections to bind each section to its
DataProcessor and each attribute to its declaring owner. Cross-check those
identities and both generated type pairs against the metadata index.
Skipping the nested-member check alone would leave the registry and
TypeIndex incomplete. Reuse the member traversal and section type ordering
measured in #821, including a section with no attributes in the regression
tests. Apply the same direct and reverse defined-type references as for
ordinary owner members, including the service-only path with no physical
tables. Preserve the existing restrictions on other nested assets and
incremental changes. A processor section needs no physical relation.

### Business process tabular sections (#1139)

Bind the section and column to their declaring identities and reuse the
physical section layout for the process owner. Registry entries alone
would leave the section without storage. Derive DBNames, DBSchema,
TypeIndex and XDTO from the same declarations. The choice parameter
references an enumeration value in metadata. It leaves the column's
Boolean storage type unchanged. Keep the existing task and route checks.

### Initial service descriptors (#1103)

The [measured registry cohort](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/initial-registry-only-families.md)
isolates the effect of descriptor-only service declarations. HTTPService,
WebService, SessionParameter and XDTOPackage use the existing static owner
path. It reconstructs the complete descriptor against the staged root and
rejects children, generated types and auxiliary bodies. Data separation
still requires a separate physical lifecycle and fails before publication.

The [standalone and composed manager controls](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/initial-generated-type-cache-families.md)
place WSReference and SettingsStorage before DefinedType in TypeIndex.
Only definitions participate in type dependencies. A standalone settings
storage reserves the global constants name while a WS reference leaves
the counter unchanged.

The [integration triplets](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/initial-multi-services-register-presentations-shared-20261203.md)
and [bot queues](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/initial-bot-queues-20261203.md)
follow root order within each family. Both use the same numbered system
relation layout. The table phase follows catalog and document members.
The manager index uses the independent hash iteration order.

The configuration module group owns the client interface row. The
[stored interface reader](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/crates/ibcmd-compiler-families/src/compiler/bodies/interface_assets/read.rs)
checks the entire nested layout. The shared panel vocabulary additionally
distinguishes standard definitions from custom ones, because the exporter
omits unknown definitions claiming standard status. Publication retains
the original bytes.

The [WebSocket lifecycle](https://github.com/Untru/ibcmd-rs/commit/cdbf05fa7e3953873859fa92c619d4e6cc4668e9)
uses an existing system table. The planner separates its initial records
from new tables. Only the measured nullable user name admits a typed empty
string. The adapters check the empty preimage and bind the inserted rows
under the same transaction or private File generation. Recovery evidence
distinguishes the mutation from a metadata-only first publication.

### Predefined characteristic chart data (#1140)

Resolve the staged .7 asset by the chart UUID and decode the complete
tree before publication. Check the hierarchy, identities and declared
value types against the owner. Retain the descriptor and asset together
with the verified physical records. Accepting only the asset would let
export succeed even if the application could not read the records.

For the hierarchical Auto profile the owner has a distinct ChrcSInf
entry in DBNames. Use the chart reservation for that relation and store
the initialized flag with the main rows. Use the actual backend for
row versions even on family-only targets without an exchange clock.

Use separate hierarchical charts with a bounded string or a single
catalog reference inside the owner's domain. Check the actual Chrc rows and read the hierarchy
and type through a COM connection to the disposable File database.
Repeat application without changing the source and compare identities,
parents, types and row versions. Verify physical records on SQL Server
and PostgreSQL as well.

Keep control-1118-typed-folders and control-1118-typed-wide unchanged.
Both contain folders and CatalogRef.Probe leaves under a nonhierarchical
String(10) owner. Establish the independent outcome for each profile
before treating either acceptance or refusal as verified. Do not infer
missing hierarchy settings, flatten the tree or substitute a string type.
