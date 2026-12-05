# Initial generated-type cache publication

The implementation covers measured descriptor-only DefinedType, SettingsStorage
and WSReference roots on 8.3.27.2214 and 8.5.1.1529. It independently round-trips
their complete descriptors using an immutable layout-bound source context,
binds generated type/value UUIDs to the complete metadata owner graph, and
publishes the registry, exact TypeIndex and declared TypeSets patterns. It
does not invent auxiliary bodies, owned metadata, a physical table or a help
cache entry. For these standalone roots, native allocates the constants name
once for DefinedType or SettingsStorage, and leaves the counter unchanged
for WSReference alone. Their insertion order is WSReference, SettingsStorage,
DefinedType; with physical owners present, the existing native hash-map
ordering model resolves the collisions.

## Independent native reference measurements

| Case set | Result | Replay SHA-256 |
| --- | --- | --- |
| Original aux and mixed, both platforms | 3 exact, 1 native malformed `versions` control retained and refused | `a37f5a48e01a308391dcdddb5096474705f777d8f715e6c9137bdc9975c90187` |
| Fresh 8.5 aux with identical inputs | 1 exact, correct native 35/35 version count | `3c261c473e798e9e34a2c2551a324a77cfe02721532c1d3b0ef64aca83715d95` |
| Standalone aux and mixed without application tables | 4 exact | `381131e91a74fb26db6adc43b6ebd99cc1e263318241f2ac53ef5f93681c5a45` |
| Three isolated generated families, two profiles | 6 exact | `870b67381f96a91b4e0f9d6c6f052f45d08ca46f999bb78c4fa408673a2fd003` |

All fourteen valid complete stages match promoted CONFIG, the raw DBSchema,
DBNames, all 16 SI payloads (224 exact comparisons) and absence of generated
application records. The original inconsistent native control had header 33
with 35 pairs; it was not normalized or removed, and the strict ordinary
versions parser was unchanged. The fresh recheck used the identical source
tree and a new base. The standalone runs show that DBNames changes without
schema/physical-table change. Mixed physical controls include the actual
reference-bearing and primitive public DefinedType variants and their
generated Catalog dependencies.

## Regression and verification

- Initial actual both-profile planner refusal: WSReference was not
  implemented. Permanent tests now exercise complete public mixed roots,
  generated identities and exact declared patterns; unrepresented auxiliary
  rows and ambiguous IDs are refused.
- Actual standalone native counter rule exposed `52` instead of `53`
  (`746db48ca9ad191c39c48a579d4d367d0cc98c149a4f9bd3d4602072d3da3d31`).
  After the allocation fix, native standalone ordering exposed the distinct
  family insertion order (`af346ca1c099afb73b193a8dce70c22e8354d54f980d9df5f64435cf1fbaccd9`).
  The complete standalone/isolated replays above are exact with the corrected
  order, including the previous mixed physical cases.
- The common DefinedType pattern traversal independently removed its fixed
  8-level recursion ceiling. A 16-node acyclic graph, repeated descendants
  and a cycle are exercised; the expansion uses checked dynamic traversal
  and borrowed pattern nodes. This is algorithmic evidence, not a claim to
  understand additional native type grammar.
- Final `cargo test --locked -j1 -p ibcmd-restructure-engine --test bootstrap`:
  68 PASS (`416edd453b441c53d65000c79897015d5f2559247a4b8a701f1a07619e283dff`).
  Both affected libraries: 236 PASS
  (`48f491f7cdf5c23ab56d300683cf97a7e388ca81f6db995b11d2a8d98e634d5f`).
  All-target Clippy PASS
  (`17d3831b43f89eaf2412f859ee3cec5e197f6215b6b7bae3a4f2ffbe2d2b96af`).
- Physical-adapter policy PASS; one new production file, three exact
  family-name classification occurrences, prior baseline unchanged. No new
  positional layout literal or application-object name.

Full native-free public File/PostgreSQL/MSSQL lifecycle and additional
defined-type consumer/child/body/metadata families remain open; these raw
planner replays are not a full acceptance of #817.

### Global type-set identity binding

The native global TypeSets keys occupy the type identity namespace. Both the
TypeId and ValueId of every admitted generated owner are checked against the
schema-owned `TYPE_SET_ORDER`, including manager-only SettingsStorage and
WSReference slots that create no pattern. The previous path admitted one
reserved-key alias (RED `9b2043e40d8261b4118de5e01338c4e6efc2455efcc73728a6f502bda00e49c2`).
All twelve synthetic pair/family/profile refusal cases now pass, together
with the positive controls: 69 bootstrap tests
(`8767e48783b8a19e9202abf35e4013dddf53410ced75caa7e43d3221ff084769`)
and 236 library tests
(`c113ae4ce202e89c870758057c9d050bca25bbab46ed836f05f30e6f58d31ce9`).
All-target Clippy (`92e2c571b0faf66ab96072398d79a8907a15e67f730664c1d34b5b60214731ff`)
and policy pass, with zero additional baseline changes. Recompiled raw
replays of every reference set produce exactly the four hashes above.

### Publish the names transition even without a new table

The planner's typed names output alone is not the executor's publication:
the portable executor merges the emitted `Params` service rows. Comparing
the six independent isolated native stages before/after apply confirms that
DefinedType-only and SettingsStorage-only change both `DBNames` and
`DBNamesVersion-DBNames` on both profiles, while WSReference-only changes
neither, despite every case creating no physical table.

The original planner incorrectly gated those two rows on newly created
tables. The permanent standalone regression failed specifically on the
missing 8.3.27 DefinedType names publication (`0f3a7462da043dec2e247dc28efe8bf92b6bd81cfe9f243ea048a3a526aad34e`).
The writer now compares the complete typed names preimage and postimage,
emitting both rows precisely when that transition changes. The same
regression passes for all eight profile/family combinations
(`3bf7d2e407ded40bd973248a8e34874c55fd7853e70560404bf06a6a0039afb6`),
together with all 69 bootstrap tests
(`51c5c4bab3fb8722eb6378212ce114f477592425591ab3b491197354a47fa65e`)
and 236 library tests
(`b043ac73dde91258f002f5677db23b717215e7e8f8ffc9d42f81d5db59bd41fd`),
and no physical-adapter baseline change.
