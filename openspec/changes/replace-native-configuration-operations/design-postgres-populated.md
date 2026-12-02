# Populated PostgreSQL S1 increment

## Existing owners and reuse

`portable::structural` already adapts complete stored rows to the shared
`ConservativeRows` algorithm, constructs genuine schema/names/SI inputs and
retains the full S1 `Plan`. This remains the sole metadata/admission and
service-publication owner. `TablePlan.insert_columns` and typed `copy_values`
(`ColumnValue::Source` / `Default`, `NativeDefault`, `FolderCondition`) own
the logical data mapping. Their MSSQL string rendering is not an input.

The PostgreSQL boundary will consume that plan in a separate populated-data
module beside `postgres_apply/empty.rs`, reusing the existing typed renderer,
lossless schema/index projection, transaction, preview, persistent catalog
locks, type reservations and exact source/physical bindings. The unchanged
empty path remains available. No new backend metadata parser, SQL translation,
fake SQL provider, default-payload codec or external dependency is planned.

The first permanent red case is a real record in an affected catalog during
string-attribute widening. Later cohorts extend measured typed defaults and
related owner/section mappings. An unrelated populated control table does
not satisfy this cohort.

## Required measurement before choosing the physical transition

Actual native application columns expose `_version` as integer DEFAULT 0;
the installed `binrowver(integer)` constructs an eight-byte value from its
argument. Neither fact establishes the complete observable 1C version.
System `xmin` identifies the inserting transaction of a PostgreSQL row
version; copying rows cannot be assumed to preserve it.

Fresh small native-oracle clones for both platform profiles must measure
table OIDs, relfilenodes, rows, `ctid`, `xmin` and the physical version column
before/after widening and added defaults, together with native DDL/copy SQL.
SQL-seeded valid records are explicitly identified as such. Reference
databases are never written; candidate calls never invoke a native tool.

The measured result decides between typed ALTER and generation-copy lowering
and the correct version policy. The common engine deliberately omits its
Timestamp column from MSSQL copy lists; PostgreSQL must not silently inherit
that omission as a version rule. Any needed shared typed-model extension is
coordinated with its owner before editing.

## Exact retained-generation decision

Both native profiles rebuilt a widened string table through NG CREATE,
INSERT SELECT (excluding the version column), DROP and rename. OID,
relfilenode and xmin renewed, and a seeded physical version17 became0.
All other seeded values, including Cyrillic/non-BMP text, survived. Thus
pack-only INSERT reconstruction cannot claim original-MVCC recovery.

The populated route retains original tables in one explicitly reported,
owned private recovery schema using typed SET SCHEMA; it does not DROP or
UPDATE their source records. The generation copy follows the measured native
version/default rule. Recovery verifies both public output and retained
originals under their complete initial locks, drops the new generation and
moves originals back. This retains original table/type/index identities,
ctid, xmin, physical version values and application cells. No unmeasured
formula for 1C DataVersion is claimed, and no arbitrary xmin injection,
hidden compensation or guessed MSSQL version is used.

The artifact is an exact local publication-recovery contract, not a portable
whole-database backup: its retained database generation is required. The
report and CLI expose that dependency, the retained schema and an explicit
finalization operation that discards only a verified owned generation when
rollback is no longer wanted. Missing, altered or unrelated generations
refuse; artifact text never supplies SQL to execute.

Private-schema ownership/ACL, complete table/type/index definitions, every
record with multiplicity and raw MVCC identity are sealed. Required database
CREATE, public-schema and object/catalog capabilities are checked before
mutations without grants or role changes. A private namespace is not an
excuse to skip retained data checks. Any new default-ACL/catalog dependency
is protected before the final snapshot; first/body/no-op and the old empty
route retain their existing capabilities and behavior.

The installed 1C PostgreSQL build also gives some declared indexes their own
composite and automatic array types. Measured SET SCHEMA moves the table and
indexes but leaves these index-owned types in public; supported ALTER TYPE
and ALTER TABLE commands cannot move those index types independently. Only
these source indexes are renamed to bounded, reserved lease identities before
retention. Their unavoidable public row/array type footprint is explicitly
sealed with its names, OIDs, namespace, owner/ACL, comments, labels and
typrelid-to-retained-index linkage. This is not a public application alias.
Both relation and type names, including automatic arrays, are reserved under
the catalog guard before mutation. Recovery reverses the names after dropping
the checked new generation, then verifies the exact original identities.
Finalization must remove all lease-owned public types with their indexes;
unexpected types, name displacement or altered linkage prevent destruction.

Full row multiplicity, typed cell values and measured version state must be
bound before publication, checked after the transition, sealed with the
recovery source and rechecked before restoration. Complete service/schema
publication remains `PublicationPlan`-owned and commits with data once.
Failures, cancellation, stale source, concurrent catalog changes and later
application records must preserve the caller's current database atomically.

The shared metadata/storage interfaces are unchanged until any needed typed
extension is coordinated. Populated defaults,
all object/section classes and full #817 acceptance remain open throughout
this first cohort.
# Finalization after application writes

Recovery requires the complete sealed public postimage, including data and
MVCC identities. An application write, even an update assigning the same
value, prevents exact recovery.

Explicit finalization may accept committed public data changes. It still
requires the sealed public relation/type/index identities and persistent
definitions, the complete namespace and public type leases, and unchanged
retained original records and MVCC identities. Under the complete initial
public/private/catalog lockset, it captures the actual public row multisets
and plain-table MVCC identities before discarding the owned retained
generation. The precommit check requires all those actual rows and identities
to be unchanged. Replacement, schema modification or retained-generation
tampering refuses before any write. Finalization drops only the verified
retained originals and their empty owned namespace; it does not rewrite the
public generation or reconstruct records from the pack.

## Measured scalar defaults and remaining reference admission

A separate two-profile native oracle added Date, Boolean, Numeric(12,3)
and a reference to an existing catalog. Its typed INSERT SELECT used empty
date `0001-01-01 00:00:00`, FALSE, a zero cast to numeric(12,3), and sixteen
zero reference bytes. Both rebuilt through NG and renewed xmin with physical
version zero. These are PostgreSQL facts, independent of the SQL Server
empty-date spelling. The lowerer reuses the typed Renderer; numeric
projection retains precision/scale in both expected and inserted records.

The genuine four-type candidate input exposes a shared S1 admission gap:
`catalog::type_entries` currently refuses descriptor reference UUID patterns.
No backend substitutes a guessed reference mapping. A separate three-scalar
input reaches and tests the PostgreSQL defaults while the original
reference case remains an explicit regression and open shared task.

## Pending generation lifecycle

Two successive real string widenings demonstrated that publication B can
invalidate A's exact recovery and finalization identities. Until a typed
successor chain is implemented, physical publication refuses an exact own
active-generation conflict before mutation, with a finalize/recover
diagnostic. This is not a namespace-prefix or generation-count rule.

The new, unpublished resident-v3 lease reuses the existing typed database
identity decoder and binds database, generation, source, context, schema
owner/closed ACL, postimage seal, and the complete current public identity
and persistent-definition digest. Only a matching active own lease triggers
the conflict. Body/no-op and ordinary data writes keep their existing paths.
Existing published v1/v2 artifact serialization and behavior are unchanged.
Multi-generation ownership/cleanup remains an explicitly open increment;
this temporary guard is not acceptance of that wider lifecycle.
