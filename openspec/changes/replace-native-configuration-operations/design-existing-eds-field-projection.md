# Existing external-source table field append in File metadata

The recorded File controls for 8.3.27.2214 and 8.5.1.1529 append one
nullable String field to an existing external-source Table. The independent
before, staged and applied snapshots retain 71 physical table definitions.
The selected owner's virtual relation number is unchanged. The Registry
inserts one record under the existing Table, the XDTO model appends the
matching property, and the complete inflated EDB owner payload changes.
Two other owners have regenerated hidden dimension identities and unchanged
EDB payloads. The separate generation metadata advances in the applied
snapshots.

## Read-only planner increment

Record the profile and inputs before projecting a cache update. The inputs
are complete active/effective descriptor inventories, original Params and
Files, and the selected affected root set. Derive the fully determined
before and after Table shape with the existing typed descriptor decoders
and the existing virtual name allocation. Reuse the EDS Registry, XDTO and
EDB projections introduced for retained recovery. The first-publication
route keeps its current graph admission and does not call this projection.

Admit only an append of one measured nullable String field to a single
existing Table, with its held owner and preceding members in the same
order. Observe the affected roots in the verified configuration census,
including the hidden identities of unselected graphs. A field identity
must be unique across the complete descriptor and generated-type census,
all inline identities, hidden dimension identities, the Registry and the
existing DBNames book. A descriptor-only change has no cache effect when
its entire typed service projection is equal. The complete old owner EDB,
Registry subtree and matching XDTO block must bind to the stored preimage.

Return the changed Registry and XDTO payloads, the complete old and new
inflated affected EDB owner payloads, and the appended field identity.
Use the exact insertion point in the retained Registry subtree and replace
the uniquely matched XDTO group. Preserve other records and bytes. This
planner has no database connector or file publication step. Retained
physical schema validation, stage rebinding under the File writer lock,
generation/vector preservation, repeat, and atomic publication require a
separate executor increment.

## Selected Table source

The intake reconstructs a closed descriptor inventory from the retained
configuration and the single declared external-source graph. It substitutes
only the selected Table XML, using the canonical relative path from the
held owner. The shared typed inverse validates that XML in the held dialect
and verifies the complete source against the reconstructed descriptor.
The append classifier compares the complete retained field prefix and all
other stored tokens, and the shared service validator checks the new field's
type, nullability, source name and identity against the retained census.
An identical descriptor yields no replacement. A valid append returns the
packed Table row with its Table and Field identities for the File stage
owner to bind under its publication guard.

The same retained-archive replay also checks the selected XML against two
independent complete staged Table rows. It SHA-256 binds both the XML and
storage snapshots and compares the full inflated Table payload. The replay
checks repeat, path aliases, wrong owner, dialect and Table identity, prior
property and field edits, a non-nullable field and a sibling identity alias
on both platform profiles.

## File publication

The selected import uses the same locked File snapshot to prove that the
ordinary apply planner accepts its prospective four-row stage. The stage
contains the Table, root, version and versions. The complete Table version
and present service stamps advance; all unrelated version entries and the
root and version payloads stay bound to the original generation.

Apply validates the declared owner, complete service inventories, cache
epoch, vector generation and physical relation census. It publishes the
Table, Registry, XDTO, selected EDB payload, refreshed service epoch and
new owner vector through the existing guarded File mutation. The vector
lists the EDS owner that changed in the sparse stage. Full-import reference
captures also list independently regenerated DimensionTable owners; the
selected File operation preserves their descriptors and Files rows. The
physical schema and application rows remain as originally held.

The opt-in CLI case reads the two SHA-bound File originals in place and
uses a disposable copy for each profile. It verifies the four staged rows,
the complete independent Registry, XDTO, Table and EDB payloads, the
exported XML, the backup preimages, repeat and refusal.

## Independent acceptance

Reproduce the current refusal using a copied compact staged File control.
Run a permanent generated regression on both profiles with an existing
field and one appended field, plus removals/reordering, stale Registry,
XDTO and EDB, and identity/prefix collision controls. Bind the immutable
archive snapshots by their recorded hashes. On each profile compare the
entire inflated Registry and XDTO bytes and all three affected EDB owners
from the staged-effective and applied descriptor maps. Check the two
unchanged owner payloads and repeat against the independently applied
state. Keep archived copies read-only. No platform executable or external
data source connection is needed. File database writes and SQL parity are
outside this planner increment.

Historical reference commits `b0ab31a46` and `91fd16f26` separate the cache
projection from application. The independent File measurements are in
`existing-eds-field-cache-20261203.md` on the original development branch.
Only the comparison result from the current implementation qualifies this
increment for review.

## Read-only replay from the independently captured File states

The exact archive contains 12 settled EDB owners per profile. The complete
Registry and XDTO replacements match the independent applied payloads
byte for byte after inflation. The selected Table Field changes one EDB
owner's inflated payload. The other 11 owner payloads match their original
values across the independent captures. The full Registry owner subtree,
the uniquely matched XDTO Table group and the exact prior EDB owner bytes
bind the projection to its input. A valid EDB body from a different
retained owner is rejected when substituted under the selected name.

The permanent Table classifier regression covers the valid append, a
changed existing field, reversal, wrong owner and aliased existing identity.
The opt-in replay additionally checks the staged-effective and applied
descriptor maps, the complete two cache payloads, the EDB owner before
and after, and the already-settled repeat on both profiles:

    cargo test --locked -p ibcmd-restructure-engine --test retained_eds_field -- --ignored --nocapture

Set IBCMD_TEST_RETAINED_EDS_FIELD_ORACLES to the folder containing the
retained two-profile extra-field snapshots. Each archived before, staged,
applied and repeated snapshot is SHA-256 bound by the replay. The test
reads those inputs without starting an infobase process. The subsequent
File executor increment must reconnect the existing held source, preserve
its dynamic and extension guards, apply the cache epoch and Files vector
from the actual staged generation, and prove atomic publication with the
separate source/apply replay.

## Inverse of one retained tail field

The inverse uses the same File publication contract for 8.3.27.2214 and
8.5.1.1529. The selected XML must compile to the retained Table with exactly
one last nullable String field removed, with at least one earlier field
remaining. The entire retained prefix, Table identity, declared owner and
other descriptor tokens remain bound. A reference to the removed UUID in an
effective descriptor, an unrepresented retained row, multiple removals,
reordered fields, or drift in a held cache refuses before any stage write.

The planner deletes only the measured Registry leaf under that Table,
revalidates the complete owner subtree, replaces the unique XDTO Table group,
and regenerates only that owner's typed EDB payload. The existing File
executor validates the same held generation under lock and publishes
atomically with the same backup contract. The relation allocation and schema
are unchanged. Repeating the selected import and apply on the settled image
leaves the complete File bytes and the backup unchanged.

The historical recovery prototype and measurements are in
[`9a6086c40`](https://github.com/Untru/ibcmd-rs/commit/9a6086c40165001fc8c23444c74becce88d62905)
and [the archived inverse evidence](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/retained-eds-field-inverse-20261204.md).
The replay binds the independently captured baseline and forward File
states and compares the inverse to the baseline. The measured inverse is
executed by ibcmd-rs. SQL publication and independent native inverse
execution are outside this slice.
