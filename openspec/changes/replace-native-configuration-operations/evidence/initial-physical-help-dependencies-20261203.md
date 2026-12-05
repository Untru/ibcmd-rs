# First-publication physical declared-type and catalog choice cache

2026-12-03; fixture revision `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`.
Measured implementation `b5953040f2e7ddc5163b709d369428d55a8a8d33`, failing-test parent
`c06dda4385bc47c0a09de0e0e7ba1d1b3426aece`.

## Native contract

Two independently generated small public-fixture controls use both aliases,
six physical direct/section members per Catalog and Document, a Constant,
Sequence dimension, Report and DataProcessor own/section members, an
InformationRegister attribute and the six Catalog `ChoiceMode`/`QuickChoice`
combinations. All dependency subjects share a native hash bucket, including
the alias type identities, to discriminate insertion order. Native create,
import, read-stage, apply, read-applied and save-CF succeeded on both profiles.
Each stage is 3,481,600 bytes; each applied 1CD is 4,571,136 bytes. No user
infobase is used; only the immutable saved laboratory snapshots are replayed.

The exact native property 24 forward occurrence list repeats identities
for different members of the same enclosing owner/section. Property 23 is
its reverse occurrence list: Constant first, Catalog, Document, Sequence,
Report, DataProcessor, InformationRegister. A direct attribute inserts the
attribute then its owner; a section attribute inserts the member, section,
then owner. Do not deduplicate enclosing uses. Preserve native hash order
for the global key lists. The nested-defined-type first-import refusal is
unchanged.

| ChoiceMode | QuickChoice=false | QuickChoice=true |
|---|---|---|
| FromForm | absent | absent |
| QuickChoice | `{"B",1}` | `{"B",1}` |
| BothWays | absent | `{"B",1}` |

The catalog cache therefore uses the schema's named mode values and strict
boolean flag, not the raw boolean in isolation. No metadata-name exceptions,
loss suppression, new physical slot literals or guard baseline changes.

Laboratory root `F:/ibcmd-autonomy-817/initial-physical-help-dependencies-18b6cfb769`,
preparation receipt SHA256 `fc835dc8d982950e55688454eb32389410f85078287391d8c0d6e51add67caa8`.
Each `<profile>/mixed-physical-help/manifest.json` records all steps and
artifact digests. Exact native HelpProps bodies and receipt SHA256:

| profile | manifest | HelpProps |
|---|---|---|
| 8.3.27.2214 | `410c187eef303bb60a1947a14dfbcbc1ca1946458c4bb0fd5695764b1aa697ae` | `f5f0279392a1ee665d433afceaad136140f0583bda97e48504698b79f558d63e` |
| 8.5.1.1529 | `0f3544e161a5406ef5a017b197e06ce0af270dda7294ebe411c5f66789d2fd26` | `020e483bd621668c3f77ad0198fdd8f53f490cc19753bac04b6a8216d61b812b` |

Both mixed cases now reproduce the entire HelpProps body byte-for-byte, as
well as DBNames, DBSchema, physical inventory and CONFIG. The controls expose
one separate pre-existing TypeIndex class-section insertion-order difference
on each profile (the only remaining SI difference). The frozen receipts
`physical-help-mixed27.json` (`cbe94856fb15e3d37fe8ab6a5577d23d14ab969f910a1a3eeed9999ff83b0673`)
and `physical-help-mixed85.json` (`b0c56bdc72640af5fabc16b8021e45ddd023d41c191d30605490c2bac001d57f`)
retain that difference; the HelpProps component does not claim both mixed
controls were already full-plan exact at that revision. The follow-up
[mixed TypeIndex phase](initial-type-index-physical-help-phase-20261203.md)
records the separate correction and fresh complete replays of both controls.

## Complete pinned Coverage and preservation replays

Read-only exact planner helper `physical-help-full-compare.exe` SHA256
`8e38885dee869cf08e3644b0f70594f5e960ade191d571bb6f6186f84751c8bb`
linked against candidate compiler-artifact rlibs. Current four native
references under `coverage-native-current-5c77-cb60ce3550` aggregate manifest
SHA256 `eb4ac27149aabd7450bf226fac270e81775c9ab2bcd6431a4e4b47273faf91e9`.

| Profile, both en_US and ru_RU | exact | receipt SHA256 (identical locale results) |
|---|---|---|
| 8.3.27.2214 | all 16 SI, DBNames, DBSchema, CONFIG and physical inventory | `c45ebc9f7c3b93c0ef032ce27be894ffd9d3a8dee75bd4d6d6a38c022e5c0a81` |
| 8.5.1.1529 | all 16 SI, DBNames, DBSchema, CONFIG and physical inventory | `23cffe96136ac9629cf0cff2cf0d2a47eacfab5c047ecf47aec56d168cbb1a7e` |

The four earlier complete Coverage snapshots also remain exact (27 both
`2ea533daeea96b215a8a8d8a1c403a9a12b9181bc0ddaa8a1a8092c278ae39ce`,
85 both `d94af97dc1fc626f6dce473c05784a06b93523e5988ab4f274e9c36228928ad2`).
All rows and table inventories were compared with the saved applied snapshots.

`physical-help-replay214.exe` SHA256
`0d97e7c116dd0fa1cb117aa1861533ce2eea075c2ce5367f477a9a6d51515535`
replaying the previously frozen integrated input index: **214/214 byte-exact**,
native snapshots unchanged, report `physical-help-replay214.json` SHA256
`60a41c4136b250bb721a346e963c4caba0dfe03827f0519a964a232d7d77769b`.

## Test-first and gates

`cargo test --locked -p ibcmd-restructure-engine --test bootstrap physical_help_dependencies::`
at the RED commit: two failures for missing owner dependency property and the
incorrect `FromForm=true` flag. RED log SHA256
`b35f16293bd491f748fdfa6a962919be371993b37416876a62a1238af32f39d`.
The regenerated tests pin native reverse occurrence order, both global key
lists, each repeated ancestor property and all six choice combinations.

With the production change, 2 focused tests and all 184 bootstrap tests pass;
engine lib 188 pass/one pre-existing ignored. Clippy `--all-targets -- -D warnings`
and fmt pass. The schema-owned choice-mode constants in the follow-up replace
literal mode-name comparisons; the unchanged physical adapter guard and a
fresh all-184 bootstrap run pass. Sealed original bootstrap harness
`physical-help-b5953040-harness.exe` SHA256
`b28262a88c80988a16addcf1fccdab15f5f306b4893ba464f62652ff94fab017`.
