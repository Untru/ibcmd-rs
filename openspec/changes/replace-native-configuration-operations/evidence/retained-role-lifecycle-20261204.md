# Retained Role leaf, Rights and default-reference projection (2026-12-04)

On the previous `b52541bcf` checkpoint the actual generated sparse File
stage of a declared empty Role acquiring a Rights body still refused the
root registry projection: `unrelated stored row disappeared from membership
projection` (the permanent test-first change was observed red, 0 passed,
1 failed). The retained leaf projection now verifies both old and new
descriptor/body inventories and returns an explicit retained identity
modification, with separate descriptor, body and registry-header facts.
All declared Role targets are validated in each complete closed graph;
an unchanged retained Rights row cannot hide a dangling reference in the
effective membership. The registry edit reuses the measured record writer,
binding the entire old record to its verified descriptor before editing
the name/synonyms, and leaves the UUID, parent, class, flags and unrelated
record bytes unchanged. No output rows are published by this projection.

The ordered default Role reader validates the exact list envelope, count,
unique declared UUIDs, and redundant first identity. The root comparison
masks only the physical schema membership nodes and the two named default
Role fields where appropriate. Other root properties are reported
separately. For the retained body lifecycle the portable stage binds the
exact body-only version delta and physical deletion kind; it never permits
a metadata-element deletion to represent only an optional Rights row.

## Independent actual native controls

Using the immutable original Role and extended Role first-state receipts
from [existing Role Rights](existing-role-rights-20261203.md), the rebuilt
read-only example `role_registry_first_pair --closed-role-retained <profile>
<ordinary> <extended>` verified complete stored descriptors, one retained
Rights modification and no membership or registry header modification on
each of the two exact profiles. All unrelated retained CommonModule body
rows were preserved from their respective preimages (two independent module
body differences per pair). The raw whole registry matched native in both
directions. The two added-default Role independent controls additionally
proved a changed ordered default list with no other root property change,
and exact registry forward/reverse. The standalone Rust 1.95 binary used
for these four comparisons had SHA-256
`60f189f48835a98fc31d302e55c65a7558e9b798d56f106280ad9752b4a99d87`.

The new `si::classes` harness ran 11 tests with zero failures, including
the retained header rewrite's exact sibling/reverse/no-op and wrong
identity/stale descriptor/duplicate edit checks. These comparisons are
not native existing-stage publication measurements.

Separate [actual File donor replay](role-existing-file-replay-plan-20261203.md)
completed the previously pending 8.5.1.1529 body edit on the same sealed
old candidate as the 27 run: nine commands, exact 17/17 schema/cache
payloads and retained physical data, strict repeat. It does not certify
the newly developed retained membership/rename/security publication.
