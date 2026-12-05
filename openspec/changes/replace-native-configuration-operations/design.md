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

An exact SQL Server build may have only first-publication evidence. For
8.5.1.1529 the separately declared initial-only capability checks its own
storage fingerprints and permits bootstrap or an empty-stage no-op. A
distinct capability admits the measured existing plain Catalog Comment and
own variable-string additions with complete typed and physical preimages;
other existing SQL Server stages still require the broader exclusive apply
capability. See [first publication](evidence/initial-mssql-851529-20261203.md)
and [existing Catalog](evidence/existing-mssql-851529-catalog-20261203.md).

File and PostgreSQL pass the explicitly selected exact-build allocation
contract through their locked portable change contexts; fields are allocated
by the same typed planner before any backend storage write. The 1529
reservation rule applies when new ledger identities are requested. Earlier
build and family-only selection retains the append-only contract. The exact
allocator validates the complete observed ledger/schema and must refuse
unmeasured allocation or historical-cleanup transitions until those are
modelled. See [three-backend numbering evidence](evidence/portable-existing-1529-name-allocation-20261203.md).

The XML stage compiler and verification share the exact compact root source
defaults for the independently observed CommonModule and Document shapes.
Only omitted fields in those complete shapes are synthesized; explicit or
unmeasured input remains intact for strict checking. See
[compact metadata defaults](evidence/compact-metadata-defaults-20261203.md).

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

## Initial Catalog and Document members

The portable first-configuration planner reuses the checked metadata member
models and existing create plans for own attributes, tabular sections and
section attributes. Initial registry classes are allocated while traversing
root objects and their members in native preorder, rather than reserving all
root classes and appending physical records later. Nested fields and their
required cache entries belong to the same first publication plan.

DBNames reservations and allocation order must follow retained native
evidence for the complete nested object traversal. The current childless
Catalog reservation formula is not evidence for objects with members.
Measurements compare the full logical schema, complete DBNames and all
sixteen SI bodies; decoded equivalence does not replace exact cache checks.
The authentic retained 27 populated File oracle and 27/85 PostgreSQL
attribute references are read-only inputs. Missing authentic 85 section
evidence remains explicit. No new native process, backend interface or
application-row payload is introduced by this component.

## Initial owned managed forms

Catalog and Document forms are separate descriptors declared by their
owner's schema-owned Forms collection. Initial admission first binds each
declared child identity and full name, then checks the owner references,
complete child descriptor and managed-form bundle with existing model and
form readers. A child cannot be shared between owners or appear unlisted.
The existing SourceAssetRegistry defines its bundle route; bytes remain
unchanged. Unknown and ordinary-form cohorts remain explicit open work.

Form registry records, parent relationships and required service properties
are generated in the same initial traversal as their owner and members.
The physical object planner may consume an owned Forms collection only
after every declared child has its validated service plan; this does not
relax the ordinary incremental create contract. Native retained 27/85
references are compared across all sixteen SI rows, DBNames and complete
metadata entries. The retained owned-form measurements cover Catalog and
Document on both selected profiles, with forty-four complete matches and
one explicitly refused native service-count anomaly; see
[owned-form evidence](evidence/initial-owned-managed-forms.md).

## Initial common resources

CommonPicture and CommonTemplate descriptors already have shared metadata models.
Their first-configuration admission must also account for resource bodies and
every native service/cache consequence. Registry-only generation is not assumed.
The mixed oracle includes admitted language/module/common-form objects and
Catalog/Document managed owned forms, with unique resource UUIDs deliberately
interleaved against traversal order. Empty-body controls establish which absence
is legal independently from nonempty picture/text/binary resources.

The existing CommonPicture SourceAssetRegistry route owns picture binding.
CommonTemplate suffix and kind-dependent source files remain with the existing
template-body owner; a fabricated fixed RawBinary route does not replace it.
Pure text/binary payload helpers move from the compiler coordinator into a narrow
compiler-families module used by both the compiler and bootstrap. The template
kind vocabulary and the strict MOXCEL reader also live there; the existing
compiler paths re-export them next to the writers and TemplateBody. The
native DCS document-boundary reader is shared as well. Error variants,
messages and byte output remain compatible. Named Rust schema facts own moved
parser bounds and selectors; no generated schema JSON or new dependency is needed.

An independent pair of empty and populated template controls on each platform
changes only the registry for the added descriptors, not the contents of the
other fifteen SI rows, DBNames or Schema. Every declared template type can
therefore admit an absent body. A present MXL body must pass the same strict
MOXCEL framing reader as the compiler; a present DCS schema must pass the
native counted document envelope and its existing XML document-role analyzer.
The separate populated AddIn controls confirm the existing binary envelope.
Build the StyleItem name map from the verified configuration identity graph;
never treat an unknown body as text or promote a guessed codec. Retained
packed bodies are not altered by the initial plan.

Before service generation changes, permanent generated/public capability tests
must fail for the actual unsupported resource family. Independent 27/85 native
measurements then retain full schemas, DBNames, all sixteen SI rows, FILES,
descriptor/body bytes and repeated-apply state. New resource cache consequences
must use typed semantic builders. Candidate cycles exclude native executables.
The initial text/binary subset does not complete all template kinds or #817.

## Initial subsystem tree

Subsystems have independent descriptor rows whose owner is established by the
parent's typed child collection, not by the row name. Bind the complete tree
before decoding references; validate identity, ownership, scoped names and
counts, and reconstruct all its descriptors through the existing closed source
compiler. Registry traversal preserves the hierarchy and native flags. The
bootstrap updates the typed subsystem membership/use-one-command cache,
help-picture and explanation entries together, preserving the declaration's
command-interface asset via the existing complete codec. No backend-specific
schema is introduced for subsystem descriptors.

The full Coverage roots also declare separately stored Forms, Templates,
Recalculations and external-source children outside Catalog/Document and
Subsystem. The initial name graph uses the same strict owned-collection
census as the incremental reference graph. It binds every child to the
actual owner, preserves the exact scope/relative source path, and includes
the actual descriptor in the closed source compiler context. Existing
service-specific bindings must agree. Name admission never substitutes for
that family's physical plan, registry effects, or complete asset admission.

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

## Initial Role descriptor and rights

Six matched native controls (empty Role, rights on a declared Catalog,
and a default Role, on both platforms) change only the registry service
row. The optional Rights row is not recreated or defaulted by apply.
The planner reconstructs the Role descriptor and requires complete typed
rights framing, unique targets and exact metadata/field bindings. The
existing portable vocabulary and native rights codec are shared rather
than using an exporter's lossy rendering as validation. Conditions are
retained as stored, not executed or rewritten. No additional service rows
are fabricated; extension-specific rights states remain a distinct
admission contract.

## Initial common attributes

Treat the common attribute descriptor as part of the closed metadata
graph, not a physical table owner. A standalone unused attribute changes
registry alone. For each applying Catalog or Document, allocate the
shared field once, after the owner's own attributes and before its
tabular sections; allocate the shared document index once after the
applying document's members. Generate applicable table fields, indexes
and XDTO properties through the existing physical-entry and type-model
builders. Initial creation has verified the complete staged descriptor
inventory; the incremental creation contract and its guard against
changed common attributes remain separate.
The lowered physical field-key guard rejects the unlimited/string-storage
index combinations that native import rejects. The XDTO property and
reference-type local names use the complete shared XML NCName domain:
native apply rejects names which may be legal in the ordinary registry but
invalid in an XDTO type. Escape attribute values in the shared serializer;
do not narrow every metadata name to a BSL identifier.

## Exchange-plan initial nodes and registration relations

Native first application allocates the Node tables ahead of Catalog and
Document tables, and creates the "this node" record from the descriptor's
declared ThisNode identity plus a newly generated record identity, current
operation timestamp and backend-specific row-version state. The complete
physical definition and typed seed values must be part of the same
snapshot/transaction publication. Neither a native oracle's random IDs
nor its timestamps are embedded as fixture-dependent production values.
The File row-version representation, PostgreSQL integer semantics and
MSSQL server-generated timestamp handling require independent matching
observations and a recovery-safe typed model.

The Node schema, all generated reference/object types, service rows,
synonyms, help properties and any content-selected registration tables
are produced together. An empty plan and a plan with populated content
are distinct measured controls. No successful partial publication may
skip the current-node record or the registration state.

The generated current-node identity is derived from a fresh publication
generation and its declared ThisNode identity, allowing exact replanning of
recovery without reusing an oracle's identity. File publication uses the
native local calendar (not UTC) and first-record version token. PostgreSQL
uses integer version zero and binds generation and clock in a versioned
recovery artifact to the exact live configuration postimage. SQL Server's
assigned rowversion is captured under the original precommit relation lock;
recovery compares those exact bytes, including after a no-op UPDATE. The
measured ordinary own/common field defaults, fixed code, scale, empty-date
sentinel, UUID/reference components and undefined ValueStorage are typed
values, not backend-specific SQL strings. Tabular sections and selected
change-registration relations start empty. The SQL Server empty date uses
the database's existing YearOffset, and padded fixed strings are verified
without collation-based equality. Native acceptance of the input source does
not excuse a malformed versions inventory; that separate failure remains
explicitly reported rather than silently accepting a truncated dump.

The CF archive-to-database boundary is distinct from that database parser.
The retained public Coverage archives on both platforms have a measured
two-pair deficit in the serialized count, with every non-service physical
row present in the archived pairs. Native load consumes the declared count,
assigns the two unconsumed trailing rows zero versions, adds zero-version
`root` and `version`, and generates a fresh `versions` identity. Correctly
counted complete archives use the same database conversion, preserving all
counted entries except the regenerated `versions` itself. Existing counted
root/version identities survive, as confirmed by native loading of a
base-free compiled CF across all three backends. Live CF conversion requires
complete pair grammar and exact physical inventory; all other payloads
remain packed byte-for-byte. Other correctly counted inventories retain
their existing validation path. The ordinary `Config`/`ConfigSave` reader
still rejects inconsistent counts.

### First ScheduledJob tables and predefined seeds

Ordinary base-configuration scheduled jobs allocate the measured ScheduledJobs
relation even when it starts empty. After all prior reference-field and
catalog-reservation coordinates, allocate jobs in root traversal order, then
the constants singleton name. The existing schema-owned extension job
table definition matches the base-configuration table. Only the registry SI
changes for these job descriptors; no XDTO or reference table-name entry is
invented. Verify the complete descriptor against the closed compiler graph.
Predefined jobs require one typed record: fresh publication-bound ID,
metadata ID in native reference byte order, descriptor text/key/use/retry
values, empty parameters, default activation schedule, zero state and dates,
and version one. Encode the independently observed logical default schedule
through the existing V8 container writer; never preserve native undefined
padding or copy generated instance identity. The two native profile cohorts
agree on the same schedule content. Bind generated seeds to the publication
identity during recovery and compare the stored bytes and text exactly,
including trailing whitespace, independent of backend collation.

### Retained ScheduledJob lifecycle

Do not reapply the first-publication defaults to existing runtime rows.
Two-profile same-stage File controls show that retained description/key/retry
metadata edits preserve the existing runtime identity and visible cells.
The native activation container is physically renewed but all 24 inspected
logical schedule streams are identical. Preserve the existing packed runtime
schedule when its logical value is not changed; distinguish this from a raw
native timestamp/padding parity claim.

The typed plan must bind the active and effective closed descriptor graph,
the job's DBNames allocation, exact schema and registry records, and a
complete runtime relation census from the held backend, including instance
ID, metadata ID and predefined state. Predefined false-to-true generates one
publication-scoped instance through the existing typed default writer;
true-to-false removes the native-designated instance. A retained-instance
metadata edit must not be implemented as delete/reseed. File joins the held
general row mutation and Config/Params updates in its existing atomic private
generation; PostgreSQL and SQL Server bind exact old rows and verify the
complete result inside the transaction. Obtain native customized and
user-created instance controls before asserting their toggle/removal
semantics. Membership creation/removal also needs explicit physical table
allocation/drop and preservation evidence; it is not an ordinary registry
leaf copy. See [existing-state observations](evidence/existing-scheduled-job-oracle-scope-20261203.md).

### Initial Constant singleton and FunctionalOption content

Every measured ordinary Constant allocates adjacent `Const` and value `Fld`
identities after reference-owner field and distributed registration allocations but before catalog
reservation and ScheduledJob numbers. The table contains the lowered value
field and the one-byte native singleton record key `0x31`, with the declared
clustered ByKey index. Reuse measured attribute lowering and typed empty
defaults for scalar/reference/composite values. The native names cache lists
constants and its synthetic `Constants` root entry ahead of reference owners;
the nil reference-type member is not a real reference type. Generate registry,
three type-index pairs (Manager/ValueManager/ValueKey), type set membership,
ExtendedPresentation and Explanation from the verified descriptor.
The XDTO ValueManager/ValueKey names are validated as the complete emitted
names; a legal prefixed type can have a leading-digit or dash metadata name.
Resolve declared DefinedType patterns through the same field-type graph for
XDTO as for physical storage. The native HelpProps type dependency graph
retains the direct type IDs and their inverse owner lists, including the
nil global summary, in their measured traversal order. Native XML import
refuses DefinedType definitions that contain another DefinedType.

A FunctionalOption binds its location to a published boolean store, and
each content target to a registered metadata identity. The native inverse
cache maps eligible metadata registry classes to their option IDs in the
native hash iteration order after registry preorder insertion, not XML
Content order. Membership option IDs retain declared option order.
Ineligible classes remain in the complete
descriptor but do not appear in that cache. Both combined Coverage profiles
and mixed owned-member controls establish the class eligibility table;
unmeasured classes refuse instead of guessing. Empty content adds no map
entries. Closed descriptor roundtrip must
validate the whole content list before publication. An unmodeled location
family or non-boolean storage is not silently dropped. InformationRegister
resource stores need their independently measured physical contract.

### Initial Bot queues

The two supported profiles allocate one `EcsBotInQueue` relation per
Bot descriptor irrespective of its predefined flag. The allocation follows
catalog/document members and precedes exchange plan members and constants
in composed controls. Its physical fields and two unique indexes use the
shared schema lowering. No runtime Bot instance or message is seeded.
The descriptor uses the closed reconstruction gate; its registry entry
has no generated type or child records.

### Bodyless CommonForm descriptors

Native 8.3.27 and 8.5.1 publish ordinary and managed form declarations even
when no form body exists. Each contributes its declared form-kind cache entry.
Extended presentations and explanations belong to the presentation cache, not
the descriptor registry synonym or the form body. Preserve actual localized
values, and use the measured root-family/hash traversal when merging them with
other presentations. Present bodies continue to require their declared type's
complete body validator.

### Sequence first publication

Sequence roots allocate the main relation, its ordered dimensions and
represented shared attributes/index names, then the boundary relation.
The main relation has Period and the actual document recorder type,
nonunique recorder index if dimensions exist, and unique dimensions/period/
recorder key. The boundary relation uses the same dimension fields and
its own optional recorder composite type; it has a unique dimension index
only when dimensions exist. Both relations start empty. Service caches
retain the native generated type ordering, document relationship and
record/record-set XDTO shapes. The mapped attribute must belong to a declared
recorder and its expanded type must match the dimension. Reject unindexable
physical key fields before publishing. A declared RecordSetModule uses the
existing typed complete module and versions-inventory validators. Native
register-record mappings require the corresponding register contract; they
are not treated as document maps.

### DocumentJournal first publication

Document journals register a nonempty ordered list of physical Documents.
Derive the document field and number representation from that list; bind
each declared column to the referenced document attributes, including the
native column type cache and ByDoc/ByDocDate/ByField index shapes. Preserve
declared generated types, registry/presentation flags and the shared
document relationship cache together with sequences. Initial journal tables
are empty; validate each owned descriptor and asset before publication.
Unreferenced managed forms share the existing complete owner/form graph and
bundle validator. Native 8.5 embedded additions use a distinct revision 6
frame: the revision 5 members followed by one quoted source-addition link.
Validate that exact additional member and all embedded roles, not an open
record length range. Applicable common attributes share their global Fld and
ByField identities with documents, allocating a missing journal-only shared
field before indexes and its ByField after own indexes. Own additional-order
columns enter the date index and one another's additional-order indexes;
shared indexed fields never enter those extras, but their own additional-
order index includes every own additional-order column. A journal column
or common field is nullable when any registered document lacks the mapped
attribute. Merge finite string qualifiers by maximum length and variable
mode if any contributor is variable, numeric qualifiers by maximum integer
and fractional capacity and broadest sign, and distinct date fractions to
the full datetime domain. Document number strings retain their maximum
fixed width when every registered document uses fixed numbers. The finite/unlimited string pair fails native
import; unrepresented qualifier combinations and unindexable LOB keys fail
before publication.

### Initial nonpersistent Report and DataProcessor objects

Report and DataProcessor share the stored generated Object/Manager and
member descriptor model, without creating application relations. Generate
the native type-index root and tabular-section groups, registry preorder,
localized presentations and form-related property cache in the common
planner. Validate complete declared owned form and module inventory before
publication; preserve their bytes. Main and auxiliary forms use the
measured nonpersistent roles, with Report settings and variant form roles
and the native priority on collisions. Owned templates are bound to the
same owner collection; a MainDataCompositionSchema must name an actual
owned composition template with a verified body. The existing complete
resource codecs validate its payload, not a special-purpose fallback.
Report/DataProcessor form wrappers carry their own localized presentation
and both platforms retain their native command record layouts: 8.5 adds
two typed roles after the legacy CurrentRowUse coordinate.

Each direct DefinedType occurrence on a nonpersistent member contributes
its own dependency and the enclosing tabular section/owner dependency.
Repeated occurrences retain the native reverse-list order and duplicate
owner occurrences. Global dependency and HelpProps insertion follows the
measured hash-map traversal, preserving existing owner properties.
Closed descriptor validation reads compatibility from its immutable input
inventory, never an unrelated filesystem path or a previous profile's
global cache. This admits both descriptor revisions in the same process.
Owned command modules and further resource/body effects still require
their respective measured contracts rather than invented application
relations or reference/XDTO types.

### Initial InformationRegister relations

Generate the root and all inline dimension/resource/attribute/command
metadata identities from the same closed, round-tripped descriptor graph.
The seven generated type pairs follow the native Record/Manager/Selection/
List/RecordSet/RecordKey/RecordManager declaration. An ordinary independent
register allocates an InfoRg number followed by dimension, resource and
attribute fields in that order, and publishes an initially empty relation.
As measured separately on the full combined 27/85 configurations, applicable
unindexed common attributes follow its own fields and reuse the shared field
numbers; the same required XDTO common-attribute properties occur in both
record and record-key blocks.
Its unique clustered ByDims key uses dimensions and optional Period;
periodic independent registers also have the ordered ByPeriod index.
Bind recorder-subordinate registers to the actual document RegisterRecords
inventory before generating Recorder, LineNo, Active and their indexes.
Periodic first/last totals add the native InfoRgOpt and selected InfoRgSL/
InfoRgSF tables without invented initial application records. Nonperiodic
totals flags do not create slice relations.

Names, registry, TypeIndex, TypeSets, XDTO record/set/key types and
presentation/help/type-dependency service properties are derived from the
verified identities; no native table copy or fallback is used. The
FunctionalOption location may reference a measured boolean register
resource in this graph. The native property 7 is write mode (not EditType),
and virtual slice names exist for every periodic register independently of
whether the corresponding total is enabled. Owned commands contribute the
same typed command-cache identity and presentation properties as native
CommonCommand values, with the distinct information-register registry class.
Unrepresented register effects, members or indexes
fail before publication until their independent controls are admitted.

### Initial empty ExternalDataSource roots

The retained public two-profile native controls contain one ExternalDataSource
root with no Cube, Table, Function or owned external storage definition. It
adds an ordinary registry record (both flags zero) and the three TypeIndex
slots for Manager, TablesManager and CubesManager in declaration order.
This is a generated metadata owner, not a local application data table. Reuse the strict
empty-source descriptor compiler, round-trip the complete stored descriptor,
validate each of the three generated identity pairs against the entire closed
metadata/type graph and reserved native type sets, and preserve the shared
generated-type section/owner order. Independent standalone and multiple-root
controls on both initially empty native profiles allocate one global
ExtDataSrcPrms DBNames identity before the constants singleton and publish
the fixed-name `ExtDataSrcPrms` relation. In mixed controls its allocation
is after catalog member allocations and before document members; the
schema relation follows catalog definitions and precedes documents.
The nonnullable binary UserId/ExtDataSrcId key and nullable binary
ConnectPrms field form a unique clustered ByUsrExtDataSrc index. The
relation has no rows regardless of whether one or many source roots exist.
No external connection or query happens; no TypeSets member, XDTO object,
application table or populated connection parameter is fabricated.
Nonempty source/owned graph and auxiliary bodies remain
unadmitted until their own descriptor and service contract is measured.

### Empty IntegrationService first publication

Four immutable generated combined Coverage native postimages (8.3.27.2214
and 8.5.1.1529, English and Russian locales) agree on the complete three
owner-specific `IntegServiceSettings`, `IntegServiceMsgBody` and
`IntegServiceExtMsgBody` schema rows, including every native field/index
property; only their assigned numbers differ. Allocation and emission are
consecutive after DocumentJournal and before Bot queues. No rows are
initially populated. The staged descriptor has no channels and contains one
manager type pair, in native TypeIndex slot zero and the registry. None of
the other 14 SI caches contains the owner or either generated type identity.
Use the shared verified generated-owner descriptor path and typed schema
builder, not a per-fixture UUID. The exact normalized native contract was
frozen in lab receipt `integration-service-coverage-native-20261203.json`
(SHA-256 `2d6d059d692f7cfd5d68632087a0dce20b103fa00c549f5c3bb983bf42650f6f`).
The pinned generated IntegrationService fixture is the red/green source.
Standalone/multiple/channel-specific native comparisons and the actual
three-backend lifecycle are additional acceptance evidence, not implied by
these full-composition field and cache witnesses.

### Initial AccumulationRegister movement and aggregate relations

Generate the closed six-slot Record/Manager/Selection/List/RecordSet/
RecordKey descriptor graph and bind every accumulation register to its
declared recorder documents. Recorder relations use a typed reference
for one document and a reference discriminator for multiple documents.
The recorder-owner cache composes each document's UUID-sorted local
register map in measured hash order and then the global map in the
same measured hash order; each register key is inserted once and its
owners remain in document declaration order. This reproduces collision
and rehash controls without altering the independently measured IR graph.

Movement relations use Period, Recorder, LineNo, Active and RecordKind
(balance only), then dimensions, resources, attributes and applicable
common fields. Native period and recorder indexes cover document keys.
Plain indexed dimensions and attributes allocate distinct ByDims and
ByProperty identities; shared indexed fields reuse a separate shared
ByProperty identity. Additional-order indexing has no AR relation
index effect. The balance totals relation includes all dimensions,
widened resource types and optional Splitter. Turnover ordinary totals
exist only for dimensions enabled in totals; turnover aggregate
relations have their measured global dimensions table, per-owner grid,
options, per-dimension dictionaries, delta, integer-dimension buffer and
state tables. All start empty. Resource numeric precision widens by six
without losing scale; a measured boolean resource produces numeric(6,0)
in totals. Unindexable totals or dictionary keys are refused.

Publish AccumRgOpt for every register in a separate pass after all
movement/totals/aggregate identities. Splitting-enabled registers
require their measured deterministic options row, with stored GUID,
booleans, decimal values and logical calendar sentinel. Convert that
sentinel as a logical date before publication; do not treat it as the
runtime publication clock. File is measured directly; SQL Server uses
the existing verified YearOffset storage rule and PostgreSQL the
unshifted logical calendar. Native SQL option-row readback remains a
separate live-backend proof.
Splitting combined with an ordinary indexed member or an applicable
plain-indexed common attribute has no measured relation contract and
is refused before allocation. An index on a common attribute excluded
from the splitting register does not activate that guard. Exact
two-profile native controls for the valid applicable-index
combination, including totals/option schema and seed readback, remain
required before admitting the combination.
Names and virtual balance/turnover names, six-slot TypeIndex,
RecordSet type set, recorder map, presentation and XDTO
Record/RecordSet/RecordKey types follow the complete graph.
Physical allocation, schema, NamesTables and XDTO visit information
registers, accumulation registers and sequences in that order. The
TypeIndex class walk instead inserts Sequence before AccumulationRegister.
Unrepresented owned assets and physical effects remain closed.

### Initial calculation charts and registers

Four frozen generated native combined postimages (27/85 × two locales)
contain twelve ChartOfCalculationTypes and four CalculationRegister owners.
The complete normalized native schemas and exact XDTO blocks match across
all four; receipt `accounting-calculation-normalized-contracts-20261203.json`
SHA-256 `390a7b827989ae844caa46ad7a13561a4ad92efedf2fa02cf7ffc6c15568c105`.
Chart main `CKinds` numbers are allocated after characteristic chart main
numbers. Native schema emission is after journals/integration services/Bot
and before CalculationRegister and Accounting charts. Each chart always
has LeadingCK standard tabular storage; ActionPeriodUse adds BaseAsAct,
DisplacedCK and a numbered CKind displacement table (late DBNames phase
immediately before CRg allocation, schema next to its owner). Chart codes,
description lengths, flags and the shared unindexed common field use
typed schema semantics. Chart types contribute the full eleven measured
generated slots and Ref/Object sets, standard XDTO row blocks and their
object properties. Native references are after Enum references, but the
chart row/object blocks occur after constants; retain these distinct phases.
The tested register graph has a declared ChartOfCalculationTypes and a
single Document recorder; its main CRg table contains period, recorder,
line number, calculation kind, active and reversal fields, optionally base
period dates, and the shared field. It has seven generated slots, the
RecordSet type set, recorder OwnerMap and Record/RecordSet/RecordKey XDTO
blocks following chart objects. No application rows are seeded. Unmeasured
recalculation objects, action-period register effects, chart members or
external source graphs need separate straightforward native evidence.

### Initial BusinessProcess and Task joint publication

BusinessProcess and Task are physically coupled by the declared Task
reference of each process. Bind the closed owner graph first. Allocate
BPr/BPrPoints relation identities in process declaration order (one
pair per process), then Task relation identities. Their owned member
and first-use common field numbers follow native physical traversal.
Generate typed singleton or composite inverse process/route-point
fields only for tasks bound to a process; an unbound task does not
receive those fields or indexes. The process HeadTask is the measured
optional composite reference regardless of the number of task families.

Route-point tables contain deterministic reference IDs in native reference
byte order and their declared TabOrder. Read the complete typed point
headers from the already staged Flowchart body, sort by TabOrder with
stable declaration-order ties, and never copy oracle data. The raw
item count and trailing counter are distinct; accept only measured
framing, preserve the stored body, and reject unknown or malformed
item or reference semantics before allocating. Addressing attributes
participate in the measured combined physical index, and owned forms
reuse the established validated managed-form route.

Publish the corresponding registry, generated slots, family type sets,
NameTables and inverse Task property map, plus the XDTO reference and
object phases. Keep unsupported member, numbering and body variants
closed pending direct native evidence.

## HelpSearch files

First and subsequent HelpSearch publication must not copy native index files
or rely on an installed platform. Separate the stored three-stream format
from the lexical analyzer: measured native document identities contain the
little-endian staged help version UUID followed by four zero bytes; document
IDs are ordered; Docs and Vocabulary are UTF-16LE CRLF records; Vocabulary
ranges partition the raw binary Postings payload; postings contain canonical
big-endian seven-bit varints for document IDs, **byte length** of each
position stream, and delta-encoded positions. The Docs numeric field is the
maximum number of occurrences of any indexed term in that document. All
arithmetic and parsing must derive bounds from the representation, not a
fixed input-size policy.

Native index analysis includes HTML textual content and explicit title,
language-specific page availability, metadata fallback titles, and linguistic
word-form expansion. Implement the storage codec independently of linguistic
rules so the same representation can be verified for all backends. Measure
the lexical and title rules on both target profiles; do not interpret an
exact storage codec or literal vocabulary as proof of morphological-search
equivalence. Empty indexes are generated only for the evidenced trigger,
not as a substitute for the contents of a help document. Keep incomplete
linguistic and incremental/recovery obligations explicit until actual
native-free search and complete publication have been proved.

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
