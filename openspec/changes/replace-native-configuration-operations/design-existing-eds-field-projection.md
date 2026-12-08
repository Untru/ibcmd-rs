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
