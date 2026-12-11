# Bounded native-free configuration repair — #884

## Measured boundary and prior work

The immutable historical design and replay reports are available at
`784f29a01:openspec/changes/replace-native-configuration-operations/design-portable-config-repair.md`
and
`f44c13cbb:openspec/changes/replace-native-configuration-operations/evidence/native-config-repair-20261203.md`.
Those reports contain the frozen File captures on 8.3.27.2214 and 8.5.1.1529:
the complete `.new` physical copies, original published schema, status 100
at structure processing and status 200 at data processing. Replay of all six
admitted mode combinations across four captures was 24/24 (immutable
index SHA-256 `0761b884bfb9cf2e5b0b16ed88270502727cc2249d1dc2a8718882bc2c20672d`).
Status 100 was byte-identical; status 200 removed exactly 341/358 declared
pending relations and restored idle generation markers, retaining the stage
and all older state. A historical native-free development smoke run then
continued all four cases through apply/export/repeat (28 zero command exits;
immutable index SHA-256 `246aa13610721eef5cd864c9e613970fda49428148f6e8e582834c27c899c686`).
Those are historical results, not a claim that the narrower current branch
can publish the full combined Coverage graph. The current executor reuses
the existing first-publication planner on compact ordinary Catalog/Document
cases, with empty pending relations only.

On File, compare every physical clone to its original prepared part (name
plus `.new`, timestamps, flags, part index, total length, bytes). The
unmodified descriptor still owns the physical identity. A projected first
plan omits only these verified complete copies and the represented temporary
mobile Files record. The old catalog is compared to the independently
bundled clean-room creation seed in memory; the raw old schema definitions
match the core reference (numbers may differ as historically measured).
Every declared pending table must have an exact intended logical definition,
an exact physical field definition and the measured ordered index prefix;
the observed pending census must be exactly that declared set. A populated
NG table requires the existing complete ordinary Enumeration proof. Only the proved pending
tables and SchemaStorage marker update are sent to one locked atomic File
mutation, retaining all other pages and the prior image as the backup.

### Prospective empty external-source Files records

The first-file planner now has a measured empty ExternalDataSource cohort
from #939. A prospective owner row is admissible only when its canonical
owner and staged generation agree with the complete held ConfigSave copy.
Its single unflagged part shares the validated initial File clock. Compare
the exact packed empty bytes and the complete owner vector with the ordinary
first planner's output. This uses the same byte-level first-publication proof
on both profiles and leaves the raw held descriptor responsible for the
entire preimage. Prospective names are omitted only in the planning view.

On status 200 the declared pending parameter relation must exist with its
exact definition, no rows and a verified empty native index. Rollback retains
the temporary owner/vector and other Files records physically; the later
first apply independently verifies them and publishes the final registry.
The compact historical interrupted Catalog/Document/EDS examples carry
272-byte owner payloads and do not represent this empty contract. The retained
full mixed Coverage interruptions still require their own family and
generated-record proofs. The new physical rollback/resume fixture assembles
only the measured empty family from an independently applied disposable donor.

The initial SQL slice owned only genuinely settled no-op. SQL Server uses the
existing dedicated transaction/precommit receipt and the complete guarded
core snapshot, with ordinary local relation and storage-visibility proof.
PostgreSQL uses the shared complete-inventory lockset and exact completion
receipt, with a retained postimage read under the same transaction.

## Bounded PostgreSQL continuation

At `07802add` the typed first-record planner exists. Its empty ordinary
Catalog/Document slice can now be proved without importing the historical
complete seed/EDS executor. The original `DBSchema` and inflated `DBNames`
must be the coherent measured creation pair, and `DBNamesVersion` must be a
non-nil native value. Only complete exact physical copies with a single
non-nil prospective mobile record and optional complete `DBNames.New` /
`.sinew` set matching the planned book/SI bytes can project to the first
planner. Existing extension and extension-restructure rows, EDS state,
any plan bearing generated row groups, malformed prospective parts, or
unrepresented names refuse. Neither a compatibility mode nor XML dialect
can select the target profile. These restrictions deliberately refuse the
full historical mixed EDS/seed captures.

Discovery binds all ordinary exact table OIDs before any payload read. A
nonmutating preview can select status 200, then releases its locks; the
destructive transaction acquires the original complete table set and all
persistent catalog locks before its first read, and binds the same raw
preimage/OIDs. The measured 72-core-relation digests are recovered verbatim
from `fc720370f` (independent native core attestation, normalized cross-DB
identities). The exact pending declaration must be an independently planned
logical table and its typed physical `NG` tables, with no extra live
relations. Under those locks, each table must be empty and have precisely
the same column/default/storage/index/constraint definitions as a fresh
typed renderer witness created and removed transactionally. Normalization
changes only the exact generated names, not physical index key semantics.
The disposal guard additionally refuses grants, foreign ownership,
comments, security labels, extension membership and unclassified dependent
objects; no `CASCADE` or permissions modifications are issued. The witness
must leave the exact original public relation/index/type OID census.

Each declared pending removal requires an exact `DROP TABLE` receipt; only
status and the created-generation blob are changed by one exact held
`UPDATE 1`. Before `COMMIT` the executor compares all raw snapshot rows,
old core physical definitions and preserved table state, and the complete
remaining ordinary-table and public object identities. In idle status 100
this same stage projection proves a no-op. Subsequent own first apply uses
the projected planner but binds the **raw** physical source, core catalog
and OIDs again under the publication lockset; its durable preimages retain
the actual `.new` and prospective service rows. The original combined
create-and-apply `StageIdentity` guard is not relaxed by continuation.

The compact tests use generated native-shaped fixtures and the synthetic
wire owner for command receipts and rollback. They do not constitute fresh
SQL catalog execution or the frozen full native-equivalent acceptance.

## Captured PostgreSQL enumeration transition

The separately retained clean-room enumeration interruption backups contain
both early data-processing cuts (two empty NG relations) and late commit cuts
(one empty NG relation and three descriptor-generated rows in the other), on
both exact profiles. Reuse the ordinary enumeration schema definition and the
first planner's typed initial-record group. Recovery admits no non-enumeration
generated records after this increment. The late prospective name/SI proof
requires every planned Enum group to be declared and its exact full typed
multiset under the original held table and catalog locks, even when the
observed relation is empty. The early phase admits only empty pending tables;
a partially or wholly missing generated set cannot substitute for the
measured late state. The independently measured 8.5.1 populated
reference storage differs from the otherwise identical empty witness only in
the storage discriminator. Bind that variation to the proved populated
ordinary Enum model, profile and column identity; preserve every other
catalog property and compare the entire typed record multiset before dropping
anything. The same projected and raw preimages continue into own apply.

## Predefined ScheduledJob recovery (7az.1)

First publication of base `ScheduledJob` tables derives the predefined instance
row deterministically from the staged generation UUID and the job metadata UUID
(including exact text fields, flags, counters, `EMPTY_PARAMETERS` and the
canonical V8 activation stream). On File, status-200 repair verifies the exact
`ScheduledJob` table definition, full index census and exact 16-cell equality
against the planner's `InitialTableRows` (refusing any text, binary, scalar or
row-count drift, and refusing any row in a non-predefined job). On PostgreSQL,
`require_enumeration_seed_cohort` admits `ScheduledJob` alongside `Enumeration`
and excludes `ScheduledJob` from the 8.5.1 populated Enum reference-storage
normalization while reusing `verify_pending_seed` for exact column-by-column
verification.

## Historical prerequisites for the broader scope

The base `e205825527fbbe22e74d1a92a1b53fe5d7938e05` deliberately lacks
the broader first generated-record publication scope. Avoid cherry-picking
all historical work merely to expose repair.

| Historical commits | Missing or unported dependencies that block that scope |
|---|---|
| `784f29a01` File repair/resume | `portable::plan_first_with_empty_extension_store`, `PublicationPlan::initial_rows_for`, `ibcmd_restructure::initial::{InitialTableRows, InitialValue, InitialDateTime}`, `file_apply::tables::initial_records` and structural first tests; `snapshot/repair/pending_seed.rs` proofs of current-node identifiers, native job activation stream, typed row prefixes. Pending external-source Files owner/vector proofs require the corresponding EDS generation plan. |
| `ce1881e41`, `547390a4d`, `d621a4907` MSSQL | The interrupted executor and resume require the above shared typed seed/EDS planner, full `require_core_schema` **and** coherent core DBNames/DBSchema creation pairing, `core_catalog_guard_sql`, exact ordinary SQL catalog/index definitions and dependency/session visibility proofs, typed `require_seeds`, and first planner/render changes that retain the raw SQL preimage while planning from the admitted projection. `d621a4907` specifically added ordinary catalog/service visibility checks; do not resurrect only the earlier deletion path. |
| `cd3a99fa9`, `fc720370f` PostgreSQL | The current narrow slice recovers `repair_core.sql`, the exact 72 retained hashes, ordinary complete-empty typed table proof and raw-source binding. The full historical `shape.rs` / index-type restoration, reserved EDS DBNames-prefix admission, EDS owner and vector proofs, and type-specific populated pending seed witnesses remain unported. |
| `f44c13cbb` CLI | Earlier broad SQL/File profile inference from XML dialect is not used: File and PostgreSQL interrupted planners require an explicitly named target profile. SQL Server interrupted routes remain refused until their own admission is ported. |

The compact current tests are generated native-shaped interruptions from
the represented stage and a separately applied donor. They establish the
bounded recovery rule for ordinary empty File EDS and the earlier generated
records. Other populated generations, nested EDS, unrepresented prospective
service records, later 400/500 states, active dynamic generation, and SQL
Server interruption require separate evidence and recovery rules for #884.
