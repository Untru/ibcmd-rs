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

## First publication of physical owners with managed forms

Reuse the owner and service measurements from a7160a594, including the ten
role cases and the collisions between roles. Read form IDs through the same
complete collection census as the inline physical members. Keep the ordered
declarations for registry and property generation. Rebuild each stored
form descriptor through the closed compiler and require the exact parsed
tree, then verify the separate managed bundle through the common form reader.
Only this initial plan accounts for the consumed collection in the physical
builder. An incremental create must still reject undeclared side effects.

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
