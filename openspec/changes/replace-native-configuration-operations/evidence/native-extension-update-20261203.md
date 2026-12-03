# Local extension registry property update — 2026-12-03

The #817 checkpoint implements `infobase config extension update` for the
measured local active-registry scope, without native processes. It does not
implement extension creation/deletion/publication or a data-separation scope
transition. The original native oracle is the independently retained tiny
8.3.27.2214 and 8.5.1.1529 registry campaign, see the
[native query receipt](native-extension-registry-queries-20261203.md), with
File flag aggregate SHA-256
`f2e02fbf8cd0eb64c76bd20dbdf758affbc736ad3d541d4daa2d44784cc7a1eb`.
No fresh native run or new F-disk write was required for this checkpoint.

## Native physical transition

On each File profile, the existing synthetic patch starts inactive, safe
mode off, unsafe-action protection off. Sequential independent native
updates enable unsafe protection, safe mode and active, set a Cyrillic
profile, replace it with the ASCII quoted/backslash profile, then enable
the local distributed-use flag. Native `scope=data-separation` refuses
unchanged with exit -1. Full before/after raw typed row census (70 File
tables per control, with no reader errors) changes **only** `_EXTENSIONSINFO`
for all twelve successful transitions, and no table for scope refusal.
The opaque CAS graph, main Config, Params, Files and other extensions remain
unchanged. These controls do not authorize altering opaque signing or
licensing material.

The native envelope's previous physical rowversion is big-endian in its
eight-byte stamp; the File rowversion has separate little-endian creation
and modification pairs. The selected creation pair is preserved, the
envelope gets the old selected modification pair, and the new modification
counter equals the records-object change counter advanced once. The native
single-row controls have zero ordinals. The File records object counter and
selected modification counter are exactly 10→11→12→13→14→15→16 for the
six consecutive updates, separately on both builds. Other row versions and
the registry record count/length remain unchanged. The selected update
clock is zero. Unknown version ordinals/counters or free-record layouts do
not enter this writer.

The wire encoder updates only the requested security flags/profile plus the
stamp; the distributed flag is a separate physical column. ASCII profile
uses marker 9a and byte count; measured non-ASCII uses 97 and UTF-16LE code
unit count. Empty profile is the existing 81 encoding. The seven complete
native row blobs from each build are byte-identical after replacing only
the original packed CAS digest and the same-width metadata UUID: these are
the exact normalized permanent witnesses. Original metadata string bytes,
version bytes, active packed digest and the unspecified trailer fields are
not regenerated. The established active registry read-only and earlier
adoption/publication guards are not loosened.

The four frozen SQL controls confirm native combined-property postimages:
PostgreSQL patch has physical version 3, previous inner version 2, and
logical zero timestamp; the two untouched new extensions have version 2,
inner prior version 1. MSSQL's engine-assigned rowversion differs from the
inner previous stamp and the zero date is 2001-01-01 at the captured 2000
year offset. A separate raw SQL pre-update snapshot of the selected patch
was not retained; this supports the existing prior-rowversion transition
model but is not an independently replayed SQL mutation pair.

## Native-free mutation owners

The CLI requires an exact name and explicit measured property options.
Remote/standalone server selection, infobase-authenticated options,
duplicate or invalid flags, ambiguous identities/names, unclassified master
or scope, and data separation are refused. The command owns only settled
local active registry updates. It verifies no live ConfigSave/ConfigCASSave,
next registry or restructure rows, no unsettled schema generation and no
main dynamic marker. Both packed active CAS formats 80327 and 80501 are
admitted only after the complete selected manifest/body part and digest
graph verifies. All CAS content remains outside the writes. More complex
extension schema/generation states, legacy manifest formats and remote
or authenticated operation remain open.

- File retains the actual writer descriptor, verifies active/next registry
  field/index layout and all rows, reads the native records-object counter
  before planning, and publishes only `_EXTENSIONSINFO` with the existing
  verified private file replacement and exact original backup. The full
  file identity is bound through publication. No other table is replaced.
- PostgreSQL retains a single read-write transaction, ordinary core
  relations with explicit locks, visibility, no inheritance/RLS, no active
  registry trigger or rule, exact registered columns, typed before/after
  registry rows, and checked `UPDATE 1`. It advances the native integer
  version exactly once, verifies the complete postimage, and requires an
  actual COMMIT tag and idle state. Error rollback must be acknowledged;
  an unknown completion is not reported as unchanged.
- MSSQL retains one dedicated guarded transaction, the registry write lock
  and full stage/CAS/schema/date-offset read locks, catalog visibility and
  no RLS or update trigger. It binds binary ID and exact previous rowversion
  as the update predicate, uses the native server-assigned rowversion and
  verifies every registry row before the existing precommit gate. Failure
  leaves the transaction owner's rollback path responsible for restoration;
  no claim is made that the database engine's global rowversion counter
  would be unchanged after a rollback.

The own same-value request is an explicit idempotent no-op (no rowversion
allocation, File bytes/backup unchanged). The native repeat epoch and
explicit profile-clear transition were not independently measured. These
are open native command parity controls, not grounds to invent a physical
write. SQL live candidate replay remains to be performed when the lab
disk reserve permits it, using a native-compatible physical preimage;
registry-only copy of MSSQL raw bytes with unrelated fresh engine rowversion
may correctly fail the epoch guard.

## Tests and evidence

Failing-first at `7856d441`: the new normalized native transition test fails
on transition 0 (`native update 0 did not change`) before implementation.
The permanent test now compares all six exact envelope transitions and
separately checks File object-generation/rowversion allocation, malformed
envelopes, invalid profile, stale epoch, preservation and repeat.

The integration test uses the tracked compact native applied File fixture,
changes multiple properties with empty PATH, compares all table/record
preimages, exact prior backup, selected packed digest/version, phase
stamp, repeated byte-no-op and refusal of pending/invalid inputs. The
SQL unit tests use a synthetic content-addressed graph in both storage
profiles and six cases each: success, catalog drift, pending state, broken
CAS, short update and complete postimage drift; PostgreSQL speaks the actual
wire protocol to a loopback fixture, MSSQL tests the dedicated-session
precommit callback/parameterized mutation. Both also cover own no-op. These
are backend execution contract tests, not live server parity.
