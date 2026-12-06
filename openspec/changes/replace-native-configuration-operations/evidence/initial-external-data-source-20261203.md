# Initial empty ExternalDataSource publication

Implementation `bb4dc8b9abb08dd0eb0bfd4384e8b8aeb7af2cb4`, red regression
`ab0c693d9665eb682613aac47e882a099ca6e117`. The exact red test failed all
eight profile/fixture combinations for missing first-application
ExternalDataSource schema/service generation.

## Authenticated native contract

- An empty ExternalDataSource root contributes ordinary registry identity
  with flags zero and three generated TypeIndex pairs (Manager,
  TablesManager, CubesManager, slots 0/1/2). No additional TypeSets member,
  presentation, XDTO object or application relation is generated. The
  12/13-owner controls reproduce the native UUID hash-map ordering on both
  profiles, including growth beyond the initial eight buckets. All three
  declared lock modes are admitted by the strict existing descriptor codec.
- The first nonempty root collection creates one **global empty**
  `ExtDataSrcPrms` parameter relation. Its DBNames identity belongs to nil,
  not an individual source. The fixed relation name has no numeric suffix.
  `UserId` and `ExtDataSrcId` are nonnullable binary(16), `ConnectPrms` is
  nullable variable-length binary; the unique clustered index
  `ByUsrExtDataSrc` contains the two IDs in that order. Do not insert a
  connection credential or parameter value, or attempt a connection.
- Standalone native controls allocate the parameter relation before the
  constants singleton reservation; mixed controls allocate after Catalog
  member fields and before Document member fields. The relation follows
  catalog schema definitions and precedes document definitions. Full native
  Coverage snapshots independently place this allocation immediately
  after the catalog member block, before DocumentJournal allocations.
- Source admission uses the existing strict empty-source codec and complete
  stored-descriptor round trip. All six type/value ID halves are checked
  against the closed metadata graph, other generated owners and reserved
  native type-set namespace. Phantom Cube/child descriptors, nonempty
  unsupported graphs, unknown auxiliary bodies and late-slot aliases are
  refused before publication. No external services or queries are used.

## Read-only exact replay

| Independent native inputs on 8.3.27.2214 and 8.5.1.1529 | Cases | Roots |
| --- | ---: | ---: |
| Previously frozen mixed public metadata with one source | 2 | 2 |
| Standalone one source | 2 | 2 |
| Standalone 12 roots (lock modes and hash growth) | 2 | 24 |
| Mixed 13 roots with Catalog/Document fields and sections | 2 | 26 |
| **Total** | **8** | **54** |

All eight independently valid native stages match the exact candidate
`DBSchema`, `DBNames`, names-version publication contract, promoted CONFIG
and **128/128 complete SI rows**. All 54 owners contribute their 162 generated
type pairs; all eight native parameter relations contain no rows and the
candidate has exactly one relation per configuration with no invented seed
rows. The helper only reads existing disposable snapshots.

The initial six-case native driver completed its first two 27 cases and
then hit a generic receipt assertion on the label `mixed` after the native
create/import/apply/read steps had returned zero. The original aggregate
manifest remains `success=false` and only its two per-case
`success=true` receipts are admitted. A fresh four-case follow-up used a
non-special mode label and completed successfully (the unreceipted earlier
mixed case is not counted).

| Immutable evidence | SHA-256 |
| --- | --- |
| Aggregate exact manifest (47 artifacts, eight completed native cases) | `417D0C19DB8D4F8CCF30094011DD553C2772B58A9038D2FAB90E2B3ADD3C252B` |
| Final read-only replay executable | `DC06C8BC60CBA05957C7EB17E1570C5E8CB6FD36BD1D49C84278DFCF69753475` |
| Original partial native manifest (two successful cases selected) | `D51B3E2E01FBAC47BC90842384614D0A721594B48B31C574F0DB84250FD1EF42` |
| Fresh four-case native manifest | `A98228EDBFC673D504D4DF187757226DA935C01D1B0627B4ED7F8D3116E60F3C` |

The helper was linked from the exact `cargo build --message-format=json`
artifact mapping of this implementation. The complete public manifests,
reports and hashes remain outside the source repository (no native
database, source export, external connection settings or raw application
payload is committed).

Verification: 129/129 bootstrap integration tests, 58/58 restructure unit,
186/186 engine unit (one existing ignored), 137/137 schema unit, Clippy
all-targets `-D warnings`, formatting, strict OpenSpec and physical-adapter
policy guard passed. No dependency or policy baseline changes.

The exact replays establish the shared planner's measured empty-root
contract, not own executor/backend or end-to-end source acceptance. Nonempty
ExternalDataSource Cube/Table/Function layouts and actual external access
remain outside this change; do not make any external connection to test
first publication. The complete #817 lifecycle and milestone remain open.
