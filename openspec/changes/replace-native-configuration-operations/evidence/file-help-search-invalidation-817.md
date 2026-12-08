# Selected existing File HelpSearch update

The change covers held publication of selected existing Help bodies in an ordinary File infobase. Each master document binds to the Help asset named by the existing descriptor graph and the shared asset registry. Validation rejects a reused Help version with new body bytes and a partial master index before publication. Surviving documents retain their stored IDs and term positions. The atomic File operation retains unrelated service rows and per-SHA index shards.

## Regression

On master `001db85ac91a1157e5709292eedb4bb6971a0bd6`, the selected existing CommonForm Help fixture hit the ordinary copy guard with `non-module body requires a typed lifecycle/service transition`. The focused test passed with the File transition and the complete master-stream codec. The baseline failure was reproduced with the final English-language fixture and exact test source from `6122e611f6537bb3fe8ded764a31bfc4790632f3`.

`cargo test --locked -p ibcmd-config-apply --test file_snapshot --test first_publication` at `6122e611f6537bb3fe8ded764a31bfc4790632f3` passed 22 + 12 tests. The File suite verifies stale and aliased Help fingerprints, missing-stream and reused-version refusals with the File and existing backup unchanged, unaffected shards and an exact repeat. The first-publication suite used the unchanged `1c-fixtures` pin `a9209ae5d14e4cc687028b43e308e9672316fed2`.

`cargo test --locked -p ibcmd-restructure --lib help_search::tests` passed five codec tests, including preservation of original document IDs and positions. The historical wire-format sample contains 196 exact read/write controls. [History](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/help-search-wire-format-20261203.md)

Strict OpenSpec and the physical-adapter guard passed. The new guarded module has an empty occurrence inventory. Existing baseline records are identical.

## Saved native stages

The frozen File stages use physical `en_US`. At the original master, the first stored 8.3.27 stage refused at the File collation gate before publishing. The same 8.3.27.2214 and 8.5.1.1529 stages then ran on temporary combined code `e445f5ed719125a3c6936df97490fc73fd2d4161` (tree `45776dc275e8f73d601f54105844295164c5032f`). That local tree combined this HelpSearch change at `6122e611f6537bb3fe8ded764a31bfc4790632f3` with the physical `en_US` prerequisite from [#957](https://github.com/Untru/ibcmd-rs/pull/957) at `207ecd8c333e473f3efe2667b7bb55ef7d74027b`.

The adapted witness calls the own File `file_apply::apply` entry point, with empty PATH and a minimal Windows process environment. Both selected Help edits on each profile matched all six inflated master streams. All four backups matched their frozen stage bytes. Repeat reported nothing to apply and kept the resulting streams. The frozen input and reference hashes were unchanged. The four disposable databases and their backups were removed immediately after each comparison.

| Platform | Frozen reference manifest SHA-256 | Exact results |
| --- | --- | --- |
| 8.3.27.2214 | `cdce5eaeb9c32b0b1d0a52717b31ad47035795b0e920a3b01246542f29a6218b` | 2 phases, 12 streams |
| 8.5.1.1529 | `9ea47390b689d307ec9fa56d73cf378efac7b6b8ebee89f25c4bf95bddf5939b` | 2 phases, 12 streams |

Combined witness executable SHA-256 `ed4e77843a19020b3a35e5fdf1dce7d9a5dbccae7657bfd5f0d67b9bfcbd7ed3`. The witness source is derived from restored SHA-256 `5222e6e1946e854b1ff1df35f0832ff3c0ccd05ec975acf9773943539a2238b9`.
