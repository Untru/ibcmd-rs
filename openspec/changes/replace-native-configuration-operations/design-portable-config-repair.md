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
the observed pending census must be exactly that declared set. Any data in
an NG table is currently outside scope and refuses. Only the proved pending
tables and SchemaStorage marker update are sent to one locked atomic File
mutation, retaining all other pages and the prior image as the backup.

SQL owns only genuinely settled no-op in this slice. SQL Server uses the
existing dedicated transaction/precommit receipt and the complete guarded
core snapshot, with ordinary local relation and storage-visibility proof.
PostgreSQL uses the shared complete-inventory lockset and exact completion
receipt, with a retained postimage read under the same transaction. Neither
executor issues an interrupted SQL recovery or database DDL.

## Historical prerequisites still missing

The base `e205825527fbbe22e74d1a92a1b53fe5d7938e05` deliberately lacks
the broader first generated-record publication scope. Avoid cherry-picking
all historical work merely to expose repair.

| Historical commits | Missing or unported dependencies that block that scope |
|---|---|
| `784f29a01` File repair/resume | `portable::plan_first_with_empty_extension_store`, `PublicationPlan::initial_rows_for`, `ibcmd_restructure::initial::{InitialTableRows, InitialValue, InitialDateTime}`, `file_apply::tables::initial_records` and structural first tests; `snapshot/repair/pending_seed.rs` proofs of current-node identifiers, native job activation stream, typed row prefixes. Pending external-source Files owner/vector proofs require the corresponding EDS generation plan. |
| `ce1881e41`, `547390a4d`, `d621a4907` MSSQL | The interrupted executor and resume require the above shared typed seed/EDS planner, full `require_core_schema` **and** coherent core DBNames/DBSchema creation pairing, `core_catalog_guard_sql`, exact ordinary SQL catalog/index definitions and dependency/session visibility proofs, typed `require_seeds`, and first planner/render changes that retain the raw SQL preimage while planning from the admitted projection. `d621a4907` specifically added ordinary catalog/service visibility checks; do not resurrect only the earlier deletion path. |
| `cd3a99fa9`, `fc720370f` PostgreSQL | The historical `postgres_apply/shape.rs` renderer/physical proof, `repair_core.sql` and `docs/apply/evidence/native-create-8.3.27/postgres-repair-core-sha256.json` core catalog attestation, `planning_source`/`project_settled` pending `DBNames.New`, `.sinew`, temporary SI and Files owner registry proofs, type-specific table/seed admission and raw recovery artifact binding. Even the compact **empty** pending-table native SQL controls require the prospective service-name/version proof. |
| `f44c13cbb` CLI | Earlier broad SQL/File profile inference from XML dialect is not used: the current File interrupted planner needs an explicitly named target profile; paired SQL interrupted routes remain refused until their own admission is ported. |

The compact current test is a generated native-shaped interruption from
the own represented stage and separately applied donor, not a fresh native
interruption measurement. Populated generations, EDS, unrepresented
prospective service records, later 400/500 states, active dynamic generation,
and SQL interruption remain outside the safe write scope. Keep #884 open
until the independent native-equivalent SQL and complete File recovery gates
are proven; the settled no-op is not that acceptance.
