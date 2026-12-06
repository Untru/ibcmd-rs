# Existing enumeration value order — #817

The measured initial Enum layout already defines the native reference bytes,
numeric ordinal, primary and ByOrder index and the ordered Registry/XDTO
projections. Retained permutation requires no DDL and no new DBNames
allocation. Reuse the existing descriptor and initial-row definitions to
derive the complete preimage and postimage, then bind the actual backend
table under the existing exclusive transaction/write session. A changed
value must move its entire existing metadata record, not regenerate its
UUID, color, name or synonym; the identity set is invariant.

The common planner proves the exact raw collection permutation, validates
the independently decoded descriptor graph and the retained relation number,
and reorders only the corresponding Registry leaf records and the complete
XDTO value block. Other Registry records/classes, other service payloads,
DBNames and DBSchema stay unchanged. The backend must compare the complete
live generated relation and its actual physical schema before editing and
verify exact rows/indexes after the atomic publication. Recovery must bind
the old generated rows, not use first-publication assumptions about emptiness.

PostgreSQL holds the existing full-inventory exclusive lock set and checks
the measured table definition plus complete generated preimage before any
publication artifact or writes. Only the numeric ordinal of each retained
reference is updated; no rows or indexes are dropped/recreated. The exact
postimage and unchanged definition are checked before commit. The retained
recovery format binds the projected transitions to the saved source and
stage, actual physical preimage and sealed postimage, and validates both
service caches against the derived projection before reverse updates. A
drifted row, definition, cache or artifact refuses before overwriting any
later work. Ordinary non-Enum recovery artifacts retain their old contract.

SQL Server consumes the same exact reason proof through the ordinary
exclusive registry/cache publisher. The retained table is locked and its
complete generated preimage, columns, indexes and permitted relation
behavior are checked before any publication write. Only the numeric order
of the proven reference/ordinal pairs is updated, with the complete
postimage checked in that transaction. For committed publication, the own
connection leaves the transaction open long enough to capture the actual
configuration postimage and original physical identities and durably seal
the inverse recovery SQL and typed journal before committing. Recovery
checks that exact database/catalog identity, complete configuration image,
and affected Enum row postimage, restores only the affected configuration
rows and ordinals, and rechecks the original state. It leaves unrelated
application rows alone; no dropping/recreating Enum tables or indexes, no
native fallback and no weakening of the S1 gate. A manifest-only request
keeps the proof without an executable inverse, like existing recovery.

Use the independent frozen initial File/SQL contracts and the existing clean
generated Enum tests for order, inverse and corrupt controls. This does not
infer the behavior of deleting an enum value with retained references or
arbitrary mixed structural changes; these remain required follow-on work.
The same-plan implementation and exact cross-backend live acceptance are
separate from the independent native same-stage permutation evidence.

## Additive membership transition

An EnumValue addition changes neither the logical relation identity nor its
schema. Bind the complete retained descriptor records by UUID (old records
must be an exact subset of new records). Reject collisions against known
descriptor/secondary/generated identities and other newly introduced values.
The typed old/new generated rows contain complete contiguous ordinals and
identical retained reference bytes. The common projection composes the
existing registry leaf membership editor with the value-family permutation:
insert fresh records at the measured owner prefix, remap the shared class
table, then permute only the bound values to the declared order. Regenerate
the complete corresponding XDTO block. This handles both an initially empty
owner and insertion among retained values, without re-creating its relation.

All three backends use the same typed transition; File writes the exact row
set in its private generation, PostgreSQL and SQL Server insert only new
rows and update only bound retained ordinals (with a one-row match assert).
SQL recovery may delete a newly added row only while the complete sealed
postimage holds. PostgreSQL's existing full preserved-data/context proof
already covers this; SQL Server additionally binds the actual dbo table
census/catalog and every unaffected table's row multiset using a locked,
order-independent SHA-256 chain of null-tagged per-field binary hashes.
Only counts and digests, not application row payloads, enter the recovery
script. The inverse rejects an altered unrelated data postimage, including
a subsequently written reference to the added value. File recovery is the
complete previous generation backup rather than an unguarded in-place row
deletion. Ordinary metadata-directed removal and reference migration are
not implied by the recovery proof; they require their own complete contract.

## Reduction and reference conversion

The semantic rule is specified by the platform's [Developer Guide 8.3.27,
§4.7.10, "Converting values when changing the type"](https://1c-dn.com/library/tutorials/1c_enterprise_developer_guide_8_3_27/?sphrase_id=1678862):
reducing a value set converts affected simple enumeration fields to empty
references, and affected union fields to Undefined. The official
[composite storage description](https://its.1c.ru/db/content/metod8dev/src/developers/platform/metod/other/i8101828.htm)
defines the reference discriminator and individual type-number/reference
components, including their inactive zero values. The
[8.3.18 platform changes](https://dl04.1c.ru/content/Platform/8_3_18_1128/1cv8upd_8_3_18_1128.htm)
also explicitly distinguish reductions that require actual data conversion
from those where no dependent records contain affected values. These are
semantic and storage specifications, not independent same-stage traces on
both current profiles.

An exact raw descriptor difference binds removed, retained and added value
identities. Retained raw member records must be unmodified, and the removed
identities must no longer appear in effective metadata. The registry leaf
transition removes only those members, preserving and reordering retained
records, and the generated relation and XDTO block are updated together.
Lower every candidate dependent field from its declared DBSchema reference
type and physical column layout. A single reference type must bind the
actual Enum allocation; a generic reference must additionally match the
stored table-number component. A union must have its reference type active.
Its inactive scalar components already have their native empty values and
are not rewritten gratuitously. Do not scan arbitrary B(16) fields as
references or apply a UUID-only update across tables. Any migration of
application data is part of the same publication transaction and requires
an exact recovery preimage. File uses the complete prior generation;
PostgreSQL and MSSQL must capture dependent records and seal their inverse
alongside the generated-row and service-cache journal before enabling
ordinary reduction on those backends.

### PostgreSQL dependent generations

The reference planner supplies a typed predicate and conversion projection
for each candidate table. Bind its complete canonical physical definition
under the same exclusive inventory lock. Only tables with an actual active
matching reference are copied; an empty or unaffected table remains in place.
Require default inactive components of every matched union and preserve all
other values, including the stored version column. Any primary/unique-key
collision must abort the transaction before publication.

Use the existing retained PostgreSQL generation machinery for matched tables:
compute the exact expected row multiset, create and verify the target, move
the untouched original relation into the owned recovery namespace, and seal
its exact identity, versions and data. The generated Enum relation itself
uses the existing locked row executor; its definition is preserved. The
combined recovery format binds both strategies and verifies the derived
reference-table census and exact generated records. Recovery reverses the
generated rows in the same transaction as the identity-preserving restoration
of the original application relations. A reduction with no matching record
uses the non-resident inverse and cannot downgrade to the ordinal-only
recovery format. Finalization accepts the current generation without
rewriting later application data, with the existing sealed namespace guard.

### SQL Server dependent generations

Do not move original securables with `ALTER SCHEMA`: SQL Server documents
that their explicit permissions would be dropped. Instead evaluate
[`ALTER TABLE ... SWITCH`](https://learn.microsoft.com/en-us/sql/t-sql/statements/alter-table-transact-sql)
between identical, admitted tables in the same filegroup. A private holding
relation can retain original allocations without moving the public securable;
its complete security proof remains required. The engine-only [switch witness](evidence/mssql-enum-switch-probe-20261205.md)
proved that the original rowversion bytes, public object ID, partition IDs
and HOBT IDs return unchanged after the reverse switch. The table's
`modify_date` changes; that specific measured mutation must be accounted for
separately, not by globally weakening the catalog proof.

Bind the same typed reference projection as the other backends and prove
the exact preimage under the publication transaction. Only relations with
actual matching references require a holding table. Switch into a unique
database-owner-controlled schema that denies direct public access; preserve
the public table's object identity and permissions. Insert the projected
rows into the original public table, allowing SQL Server to generate its
rowversion column, and compare the full expected non-rowversion multiset.
Check the complete unselected catalog; for selected relations distinguish
the unchanged structural definition from their switched allocations.
Unsupported storage or behavior must abort without publication.

Seal the private allocation and row digests, the exact public postimage,
the generated rows and configuration services. Recovery requires that
postimage to remain intact and switches the original allocations back into
the public table, restoring original rowversion bytes without rebuilding
the securable. Finalization instead verifies the private and public catalog
and removes only the owned holding generation; later public DML is not
reversed. Keep the no-match inverse separate from ordinal-only recovery,
even when no private schema is needed.
