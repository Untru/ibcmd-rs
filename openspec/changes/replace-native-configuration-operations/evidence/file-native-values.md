# Measured File rebuild values — #817

## Native observations and limits

A clean-room hierarchical catalog with two items, one folder, two section rows
and one unrelated control record was written by native 8.3.27.2214. The native
ibcmd SHA256 was
`11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b`.
Eleven retained native snapshots cover add, two widenings, removal, ordinary
object touches, no-stage apply and genuine deleted-slot reuse. All application
indices validate. The immutable native comparison receipt has SHA256
`2613fbdb5e8aa550cacaa81916a91b6463456b86760bd1f419fadc4630f41719`.
No application source, binary fixture or third-party implementation is added.

Added applicable main/section Date fields contain seven zero bytes. An
item-only Date on the folder is NULL. Existing Date `20240229123456` survives.
The logical year-one default and SQL Server date offsets do not establish the
native File rebuild encoding; the earlier compositional inference is disproved
for these actual rebuilds.

An ordinary touch changes I001's four little-endian RV words from
`[1,1,1,1]` to `[1,1,2,0]`, with data-object change counter two. Widening and
removal reset it to `[1,1,1,1]` and the new data object's counters to one/one.
A genuine delete/reuse makes A000 occupy physical slot two with native version
`[2,0,2,0]`, while primary-ID order is slots `[1,3,2]` and code order `[2,1,3]`.
The next rebuild produces RV `[1,1,1,1]` at slot two and ordinals zero/two at
slots one/three: both RV halves follow physical live traversal, not an index.

The ordinary seed transaction's unrelated control has RV `[1,3,1,3]` at its
first physical slot. That counter crosses tables during normal writes. Only
one RV-bearing populated table was structurally rebuilt by the retained
oracle; its section has no RV. Restarting a cursor independently for multiple
populated RV-bearing table rebuilds is therefore unproven. Preparation refuses
that unresolved batch; empty tables and explicitly copied source RVs do not
consume generated ordinals. A native two-table rebuild experiment is still
required before that admission can be extended.

## Writer boundary

`Object::allocate` creates an unwritten object at counter zero. A newly defined empty records object stays at length/counters zero; its first
nonempty content replacement creates generation one; previously GeneralDefine wrote
empty content and then records, producing counter two. The FileDB RV helper
uses this same initialization protocol and checks the actual u32 ordinal wire
width. Migration applies it only to GeneratedRowVersion values. An explicit
Source mapping keeps its bytes. The API remains crate-private and returns
mutations for one held-descriptor publication; no structural CLI route is
introduced.

## Own component comparison

A private harness links the own crates and includes the same private typed
migration/tables modules. On fresh copies of the exact native before snapshots,
with PATH empty, it prepares and publishes application-table mutations once.
All populated cases (add, widen, remove, deleted-slot reuse plus widen) match all24
raw and typed records, every field/index definition, every ordered index entry
and data-object headers excluding allocation-page addresses. All indices
validate; the unrelated control remains exact. Native snapshots remain intact.

The main index object's internal change/length counters are one/one in the
candidate and17/six in populated native output (six/six for the empty main index). Both versions contain the exact same
ordered keys/record numbers. This storage-history difference is retained in
the receipts; no whole-file or raw index-object byte parity is claimed.
An additional empty-table comparison checks native zero-length records objects
and their first-generation boundary. The component harness deliberately keeps source CONFIG and service schema;
it proves the data-migration executor, not an end-to-end configuration apply.

## Verification and remaining acceptance

Permanent tests cover measured Date/RV defaults, explicit source RV copying,
non-index physical order, deleted tail slots, existing main/section records,
interior deleted slots with repaired valid source indexes, folder NULLs,
preserved nonempty dates, native wire bounds and late refusal
preserving the complete source and prior backup. Failing-first receipts include
unmeasured RV/date refusals and old data-object header two/one versus native
one/one. A separate regression covers the unresolved multi-RV-table batch.

Native 8.5 measurement remains open. The only attempted cleanup of the new
completed native cache was rejected before execution with `blocked by policy`;
no deletion or retry occurred. Free space did not meet the fresh-profile
preflight, so no native85 claim is made. Indexed Unicode/nullable-key/VB work,
structural planning/CLI integration, data registrations and the complete
backend/profile cycle remain open under tasks3b/4a/4b/8 and issue817.


## Component verification receipt

- `cargo test --locked -p ibcmd-filedb -p ibcmd-config-apply`:334 passed,
  zero failed. One pre-existing opt-in live PostgreSQL snapshot test requires
  a separately selected disposable clone and remains ignored; no test was
  added to that exclusion.
- `cargo clippy --locked -p ibcmd-filedb -p ibcmd-config-apply --all-targets -- -D warnings`:PASS.
- Staged physical-adapter policy and strict OpenSpec validation:PASS. No
  baseline entry was changed.
- Five private candidate cases, including the native empty-table snapshot,
  ran with empty PATH and no native invocation. Final comparison SHA256:
  `0bb9c28f64a84a7079e84b4f15061a9c4c93d52dd2a3bbc6c77c9eb944c41ac1`; source-inventory SHA256:
  `c94a3fc3a26d4ed1d1e9e94c022dc20307716a37ede8f97d8b710c1747ef9749`.

The full branch `cargo xtask affected` inventory includes prior increments
and requires the integrated root/full CI gates. Those gates are not claimed
by this bounded component; the integrating reviewer must run them before PR
readiness. Source tests, compiler checks and candidate runs use the dedicated
component target; no shared parent target or foreign process was modified.
