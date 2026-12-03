# Existing nested EDS Table Field cache transition

The native extra-field controls use the same compact generated external-source
configuration on 8.3.27.2214 and 8.5.1.1529. One existing Table gains a final
inline nullable string Field; three external-source owners also have native
regenerated hidden DimensionTable identities. No new virtual relation is
allocated. The actual native preimages and postimages (not the candidate's
initial allocator) are the oracle.

Both profiles expose 32 active Config rows before and after the publication,
33 staged ConfigSave rows, and 71 unchanged physical table definitions.
Only the `data` members of Config, Files, and Params differ between the
native before and applied physical snapshots. The native Registry record
count increases from 59 to 60, preserving the class list and adding the
Field directly after the existing field of the same Table. The XDTO Table
Record gains one corresponding nillable property line. The EDB owner body
retains its allocated virtual table name and adds the Field's typed source
column; two other affected owners' EDB bodies remain byte-identical. The
ordinary cache-version epoch is separate from these payload changes. Native
repeated snapshots match the applied snapshots exactly.

| Profile | Manifest SHA-256 | Before snapshot | Staged snapshot | Applied / repeated snapshot |
| --- | --- | --- | --- | --- |
| 8.3.27.2214 | `1ea3abdd2f60f337a2ca1280bb735df30afe5365407fbc0dd5f7d490032c8bca` | `ef5cf6af4f334a21db18252d99bf4edff294175f0015e73d453b3cf2f48b7b5e` | `080dd82fdbe5c9260c662aaef9328b70d70165474ea936adb60109b69aa86be8` | `bfb154d8a9dab5fb11bfd82f14236fefd310ce6fba17434afab86b698d6f9731` |
| 8.5.1.1529 | `463b04783bc05dff918ef64abf6cfd409ed686b7158c5465829b692beb20a0a0` | `2fa204e8c4810a685de63d7ab7160b0758ae489dafdb70763ae53dec4590a1a6` | `19bee63ce28f1443689d0a5a3814e1639df92536c643ff33c86b986d614a2f25` | `22d22caad85673f00937c768d480b964c6b2381b842b4986f5483c3a943b4f8c` |

## Pure source-bound service plan

`bootstrap::project_existing_eds_fields` accepts the immutable active and
effective packed descriptor maps, the actual stored Params and Files, the
caller-admitted affected root identities, and the runtime profile. It calls
the existing closed descriptor compiler and typed EDS projection, rather than
guessing fields from cache row names. The existing registry subtree and Table
XDTO group must match their old source projections exactly; the actual EDB
Files body must match the old projection with the persisted DBNames allocation.
No number is allocated. A new field cannot alias the existing registry,
raw descriptor inventory, generated/hidden identities in the bound
top-level and complete EDS census, or the virtual-allocation identities.
The changed table's whole typed XDTO group is spliced at its unique old
position; unrelated XDTO ordering and Registry records are not regenerated.
Hidden identity or comment changes with identical typed consequences retain
the existing owner body and need no cache payload update.

The plan returns only changed packed Registry/XDTO rows, the old/new
inflated EDB owner states, and the typed identities of appended fields.
It does not authorize unrelated raw descriptor changes or perform a database
write. The caller must supply the actual globally admitted stage, combine
these payloads with its vector/epoch transition and verify its locked
preimages. A changed field shape, removal/reordering, new class allocation,
ambiguous prior group, stale service record, missing owner or unknown graph
does not produce a plan. This is service projection evidence, not a claim
that end-to-end existing EDS apply is already complete on all backends.

## Regression and offline native replay

The generated compact existing Table field test fails before the transition
is implemented on branch base `e29383bae` (0 passed, 1 failed, receipt
`91e161dee103214b0989800ea62dc1ca31a3eebd9af5ab628e962ed94b4a3166`).
The fixed source commit is `b0ab31a46421f11adeb53167dd6d6db668f63108`.

| Local gate | Result | Receipt SHA-256 |
| --- | --- | --- |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap existing_eds:: -- --test-threads=1` | 1/1, both profiles; exact native-shape append, hidden-only no-op, missing rows, stale Registry/XDTO/EDB, duplicate allocation, removal and hidden-identity collision refused | `22df6d8e8cb7d102c4294976c94a04c8d94277e6c36e62799fb1074850fc533c` |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap -- --test-threads=2` | 201/201 | `d1377be3098a8982a76b548bdcb24b1112a9fb813892d571fc846752bb400a28` |
| `cargo clippy --locked -p ibcmd-restructure-engine --lib -- -D warnings` | PASS | `fe1188c6a7cc4143c1d6d2d75314bde6e6b72c884fc97deb6b26530f55469e03` |
| Physical adapter policy | PASS; exactly one new zero-occurrence path, all existing 448 entries unchanged | |

The reusable offline example `existing_eds_transition_oracle` takes a profile,
three immutable snapshot files and the affected owner UUIDs from the bound
graph census; it cannot write an infobase. It was built on the exact source
above, SHA-256 `fdf9a5696d46d8c97b08b3a18643af071ed0777faad562cd7af9381f00cd35cb`.
For each profile it independently invokes the pure plan on the staged-effective
and the applied descriptor maps and compares complete inflated service payloads
with native. No compression-level normalization of the inflated payload, new
native process, native database or cache write was used. The native source
snapshot hashes are bound above.

```text
cargo run --locked -p ibcmd-restructure-engine --example existing_eds_transition_oracle -- <27|85> <before.json> <staged.json> <applied.json> <owner-id>...
```

| Profile / effective source | Registry/XDTO | EDB pre/post owner payloads | Repeat |
| --- | --- | --- | --- |
| 2214 native staged-effective | 2/2 | 3/3 | no changes |
| 2214 native applied | 2/2 | 3/3 | no changes |
| 1529 native staged-effective | 2/2 | 3/3 | no changes |
| 1529 native applied | 2/2 | 3/3 | no changes |

Thus all 20 cache/owner comparisons matched byte for byte after inflation,
including the two unchanged owners per transition. Both repeated plans
return no changed cache rows and identical owner states.

| Receipt | SHA-256 |
| --- | --- |
| 2214 native offline replay | `21d2ecd6c068cef12cb8665b3c31d7bb5994854eb291b174d2f183d59e608fac` |
| 1529 native offline replay | `b731802ea6a09dd3fe90ba9b11b5bf5cc2d83ce0b50395236907b5e95454945c` |
| 2214 projected Registry payload | `e495d36418b8846afb33a6d7bd7e52552d1dd4d5eef497a8fe193085c3e6ff91` |
| 1529 projected Registry payload | `d9cbb1c4ee6fe51fc1d09d15583976770b586faa9703f25505680b56b5d40af5` |
| Both profiles projected XDTO payload | `75578c21489fcd02be318f2b9d9493cfbd2b73550539c723c953eeabb4a66372` |
