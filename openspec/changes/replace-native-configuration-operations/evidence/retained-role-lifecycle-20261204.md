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

## Actual prepared File stages and integration checks

The first real CLI regression uncovered another independent issue: a
deletion-only source edit (remove the optional Rights body while retaining
its Role descriptor) updated the versions inventory without renewing its
generation. The locked projection then refused with `staged generation
reuses an active generation with a changed history or versions map`. The
common CF edit writer now allocates a new generation for both a row edit
and a deletion-only edit; a true no-change edit retains the original map.
The snapshot consistency check is unchanged.

On Rust 1.95, `cargo test --locked -p ibcmd-restructure-engine --test
bootstrap registry_only::` passed 9 tests, and `cargo test --locked -p
ibcmd-config-apply --test first_publication` passed 7 with the explicit
native-manifest test ignored. `cargo test --locked -p ibcmd-restructure-engine
--lib si::classes` passed all 11. The root integration tests
`file_infobase::existing_role_rename_retains_the_owner_and_unchanged_rights_in_source_stage`
(previously red on the actual removal-only import) and
`file_infobase::default_role_source_stage_clears_the_pair_and_removes_the_bound_role`
each passed, exercising both platform profiles without platform commands.
Both prove the complete prepared generation against a real disposable File
database, not actual structural/security publication.

The Cargo-built `role_registry_first_pair` example (SHA-256
`6e3d47217a3037e983423b3503032ab62be76bd7587251236e557844f363cf13`)
repeated all eight independent saved first-state controls, four per
profile: mixed cohort, empty-to-rights Role, empty-to-default Role and
retained Rights body. Every comparison matched the entire native registry
in both directions; the same-stage native assigned-user oracle is still
required before enabling structural Role publication.
