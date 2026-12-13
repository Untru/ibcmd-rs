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
