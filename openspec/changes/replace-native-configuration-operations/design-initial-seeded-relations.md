# Initial publication can contain generated application records (#817)

## Evidence and scope

The first native application of a configuration does not always leave all
new application tables empty. Independent public, generated Enum fixtures
with zero and three child values were measured on 8.3.27.2214 and
8.5.1.1529 (both an enum-only configuration and a mixed configuration with
Catalog, Document, owned forms and common resources). Values are inserted
in descriptor order at ordinal 0, 1, 2. They are configuration-generated
records, not an existing user's application data. Repeated native apply
keeps the same rows and all sixteen inflated SI payloads.

The logical table entry has two nonnullable fields, ID typed as a reference
to the enumeration table itself and EnumOrder as `N(10,0)` (not an integer
type marker). `ByOrder` is unique and covers EnumOrder followed by ID; the
reference identity is a unique primary key. A File reference value uses
RFC UUID bytes `[8..16], [6..8], [4..6], [0..4]`. The empty enum still has
its table and caches. The exact serialized schema and key/record facts
were read from the native outputs, not inferred from the XML.

Both profiles allocate all initial physical root names in metadata order:
Reference, Document, then Enum; the member allocations follow, and the
existing native singleton constants reservation follows the remaining
physical allocation. Enum values themselves do not allocate DBNames
numbers. Registry records are the enum owner followed by its value
children in descriptor order, with their schema-declared class; TypeIndex,
NamesTables, TypeSets, HelpProps, Synonyms and the XDTO valueType with an
empty enumeration plus each declared named value are part of the same
initial traversal. These cache facts are distinct from storage defaults.

Retained complete File native evidence (SHA-256):

`17d3fe6a193ce09afb34f8459718b305e1b874d22314d73b7d7a471df9c649be`.

The independent complete public Coverage cache census additionally binds all
13 actual Enum objects (six on 8.3.27, seven on 8.5.1.1529) to their XML
properties and raw native records. For each object the registry's first
flag is zero and its second flag equals UseStandardCommands; HelpProps
emits the QuickChoice boolean property 10 only when enabled, followed by
the Ref property 3. This includes explicit disabled QuickChoice and enabled
standard-command variants and the 8.5 color-bearing value. The census
receipt SHA-256 is
`c018073fce536fd8ec8590685ca91a3821974865839b7f083a639f462489985f`.
Initial Enum TypeIndex uses Ref/Manager/List slots 0/1/2 in the descriptor
generated-pair order. Native XDTO puts the enum `AnyMDEnum` value-type
blocks after Catalog and Document reference lines but before their
object/section blocks, starting with the empty enumeration and then
every value in descriptor order.

Independent SQL native import/load → apply → repeat on the same generated
empty and nonempty enums also established identical reference bytes and
ordinal values on both PostgreSQL and MSSQL profiles. PostgreSQL uses
`bytea NOT NULL`, `numeric(10,0) NOT NULL`, the unique ID primary index and
unique `(EnumOrder, ID)` btree. MSSQL uses `binary(16) NOT NULL`,
`numeric(10,0) NOT NULL`, a clustered ID primary index and the unique
nonclustered `(EnumOrder, ID)` index. Both repeat states are identical to
their first states, and all disposable SQL databases were dropped after
snapshot verification. A previously verified own binary initialized the
empty SQL databases; native import/load and apply are the oracle operations.
Native 8.5.1.1529 MSSQL XML import returned success but omitted the root
and version rows, and native apply created no enum tables despite success.
This incomplete reference is not a successful oracle. Using the exact
CF saved natively from the corresponding native File configuration, the
independent MSSQL 8.5.1.1529 load and apply produced the expected schema,
indexes and all three rows. The incomplete XML behavior must not become a
target for the tool to reproduce. SQL evidence receipt SHA-256:

`4820f7155c0cdc89096199b110a4d958f0590280af49528287f5e4be54b6d867`.

This design is a staged increment under the existing full #817 change.
The full metadata family, populated modification, extension, Unicode
collation and complete all-backend acceptance tasks remain open. Do not
admit unmeasured Enum forms, assets or other descriptor variants on the
strength of a small enum-only test.

## Decisions

1. Use the existing bootstrap descriptor/semantic owners and shared
   physical schema/DBNames/cache serializers, not a new reflection parser
   or a backend-specific list of names. Add only measured Enum semantics;
   read members from the schema-owned EnumValues collection. Validate all
   owner/child UUIDs and aliases, generated types, assets and references;
   any uncovered semantic layout refuses before publication. Preserve
   existing incremental Catalog/Document and extension behavior.
2. Extend the shared first publication plan with **typed initial rows**
   bound to the complete created physical table definitions. Existing
   empty-table plans represent no rows; the seed model must validate the
   target, complete column layout, type, width, row/key uniqueness and
   exact contents before a backend sees it. Initially only the measured
   reference/ordinal value shape is admitted. Other seed-producing families
   may extend the same type using measured native facts. Use one reusable
   canonical UUID-to-reference encoding, consistent with the existing
   MSSQL extension producer, and do not copy a second codec into each backend.
   Do not transport opaque SQL, XML paths, or raw native table pages as the
   seed plan. Physical ceilings follow actual fields and representability.
3. File uses the existing guarded `Mutation::Define`/general-table writer
   with generated typed records instead of `rows: &[]`; schema, records,
   indexes, all configuration/services and backup publish in the same
   private generation. Reopen and verify exact typed rows/keys, and exact
   old file recovery. Existing atomicity and path custody stay mandatory.
4. PostgreSQL uses the existing typed renderer and transaction, creates
   the generation with exact column/index types, inserts typed seeds and
   verifies the final full relation definitions and exact row multiset
   under locks. First recovery must bind the generated row postimage to the
   durable artifact and complete created generation/catalog proof; legacy
   empty-table artifacts retain their original exact validation. Unknown,
   missing, unbound or changed data/definition proof refuses prior to any
   destructive operation. Recovery may remove exact generated rows and
   their new table but never mutated or extra application rows.
5. MSSQL uses the same plan with typed physical SQL lowering (not SQL
   translated from another backend). Generate exact seeds after creating
   the table and its indexes; compare complete expected and actual row
   values in both directions (including counts) within the guarded first
   transaction. Recovery SQL locks the created table, checks exact structure
   and exact seed postimage, and refuses any drift or unrelated rows before
   it restores service/configuration preimages or drops anything. Existing
   empty-plan recovery must still refuse *any* inserted records.
6. Do not expose first Enum capability via public apply until all three
   executors consume and verify the typed rows; planner-only parity is not
   whole-cycle acceptance. Wrong, duplicate, missing or unsupported seeds
   are negative tests. A native-only reference can be generated in an owned
   lab; the compiled production candidate must never launch native 1C/Java
   and should have an empty PATH for the actual acceptance cycles.

## Verification

- Failing-first permanent generated cases for an empty Enum, ordered
  nonempty Enum, mixed physical root order, invalid/duplicate identities,
  wrong seed target/type/duplicate key, and unrepresented assets. Verify
  complete raw schema, DBNames, all sixteen SI payloads and File storage
  against the four independent native snapshots retained in the lab; add
  any uncovered variant to the synthesized public Coverage corpus as
  appropriate and preserve baseline. For SQL use independent native
  before/after/repeat references and compare exact physical definitions and
  generated rows, not just counts or configuration XML.
- Actual candidate create/import or load/apply/export/repeat and recovery
  from fresh disposable File/PostgreSQL/MSSQL databases on both profiles.
  Compare all logical and physical postconditions, generated records and
  exported sources with independent native expectations; no native process
  in candidate runs. Use the existing labelled-binary receipts and required
  gates. Fault injection/changed rows/new rows/stale source must leave the
  complete previous generation or current exact postimage unchanged.
- Legacy empty-table positive and altered-empty recovery negatives remain
  green, including the existing PostgreSQL type/index/catalog binding
  proofs. Fresh review before integration of this increment.

### Initial typed model checkpoint

The previous labelled CLI on disposable copies of both complete native
enum-only stages refused `first-application schema/service generation for
Enum is not implemented`, preserving each original file hash and creating
no backup (RED receipt SHA-256
`4efa4280192e512ae228eb3d6877ae0bb9c2a05f2875b36520a32d1088d632be`).

The new lower portable model uses the existing DB schema and physical
lowering, binds each seed group to the exact typed relation including all
column widths and keys, and validates target, types, key uniqueness and
numeric representability without sorting away descriptor order. A focused
intermediate test was red when numeric width could drift despite identical
column names; exact definition binding corrects that admission. The same
reference byte helper is reused by the existing MSSQL extension value
producer. `cargo test --locked -p ibcmd-restructure` (55 passing tests) and
all-target clippy with warnings denied pass. The portable-model-only native
replay compares complete raw enum schema entries and all native row bytes
for eight enum tables in the four File oracles (12 records total), with the
two applicable SQL profile pairs also checked: all exact. Receipt SHA-256
`6f6ce98ef7fedf695ead38039f965fd8b26f29f8dab51dec125f76b5f42c34a6`.

This is not a public Enum-apply success: the metadata/service traversal,
three backend publication consumers, durable recovery integration and
root-level verification are still required. No acceptance task is closed.

The initial-only enum cache codecs also have independent native-wire
measurements. Rebuilt `HelpProps::enum_entry` and `enum_type_slots` from
the actual descriptor on six immutable native File snapshots (both full
combined Coverage configurations, both enum-only and both mixed); all 21
entries equalled the native typed entries, including QuickChoice true and
false. The two full Coverage snapshots cover 6 and 7 enums respectively.
Receipt SHA-256 `bc8a4ba8d59d1653657f230c889855994ab38cf453159bd6a228614a18dc25ed`.
The initial XDTO EnumRef block unit test reproduces the complete mixed
native inflated XDTO SI on both profiles (1,121 bytes; SHA-256
`457b7b9778f2bb65291df3f6234b1c768eccb6fc0aa4e9d416f8e1a149c87125`),
alongside negative identity and value-order checks. Incremental XDTO
generation remains unchanged. Complete initial registry traversal and
backend publication are still separate requirements.

### Predefined WebSocket clients in an existing core relation (#817)

The initial native apply has another typed record target: the core
`_WebSocketClients` relation already exists before configuration publication.
The combined public Coverage 5c77 witness has no rows at create or load,
then has one row for the sole predefined WebSocketClient, with no generated
relation or DBNames allocation. Two independently generated controls on
8.3.27.2214 and 8.5.1.1529 establish multiple predefined owners, nondefault
connection values, duplicate headers and a byte-identical no-op repeat.

The portable plan shall carry the existing-table seed group separately
from newly created relations. Bind it to the complete schema-owned native
system relation; the nullable IB user cell is measured as the empty string.
The actual backend shall validate the relation identity, typed definition and
empty first-publication preimage under its existing publication lock. Seed
rows and the configuration/schema/services shall publish atomically. A
failed check or transaction shall leave both preimages unchanged. The
existing SQL recovery artifacts shall bind and verify the complete seeded
postimage and exact original relation before restoring the empty preimage;
the File backup restores the entire prepublication file. Do not recreate or
drop the core relation. An already applied configuration remains outside
this initial transition and requires its own update semantics.

The native connection payload carries a versioned value-storage envelope,
raw UTF-8 BOM brace text with the timeout, user, password, proxy/authentication
flags and the typed string map. Header keys are case-sensitive and the last
exact duplicate wins. The native map order depends on insertion/placement;
logical header-map equality and complete native framing must be preserved,
with byte order measured separately. Generated instance UUIDs derive from
the publication generation and owner identity, as for scheduled jobs.
