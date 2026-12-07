# Measured File index brace weights — #884

Two immutable interrupted first-publication File images, each observed at
status 200, provide independent `ru_RU` index measurements:

| Profile | Image SHA-256 | Image bytes | Brace rows in FILES |
| --- | --- | ---: | ---: |
| 8.3.27.2214 | `6552248e50550e25e97a4a4e1f9b61aecc6334c33736427033bb4fb5dbf5503a` | 35545088 | 1 |
| 8.5.1.1529 | `9b8198b7b2b373965177a8b8895ab2d12d0cc1da0e69ecc9106e6ea03e4a2c96` | 40886272 | 1 |

On the pre-change own CLI (`b3e568e3177cc60f29ab0ce2767273bea47c9b96`,
production-identical to `a91955a36383cdea03cd1a7a711b126bde68d265`),
the 27 copy refused `config repair --rollback` before writing because
the opening brace in a FILES index name was outside the measured weights.
The input and disposable image remained byte-identical; exit -1.

The narrow measurement joined live FILES record numbers to every complete
decoded 392-byte physical index key through the existing read-only FileDb
reader. Removing the known Latin/digit/hyphen weights of the braced name
revealed identical `0A B7` (`{`) and `0A B9` (`}`) weights on both profiles.
The complete secondary-strength terminator, part number and padding matched
the existing encoder, independently of the captured identity. After applying
these two Russian-specific weights, every regenerated FILES key in both
immutable images compared byte-for-byte to its actual physical key. The
input image hashes were unchanged before and after both measurements.

The permanent clean-room synthetic key test
`index::tests::russian_braces_preserve_complete_index_key` was RED (0/1,
opening brace refused) against the old code, then GREEN (1/1). It compares
all 392 bytes, including case equivalence, and preserves refusal of
unmeasured POSIX brace and unrelated character cases.

`cargo test --locked --offline -p ibcmd-filedb -- --test-threads=2` and
`cargo clippy --locked --offline -p ibcmd-filedb --all-targets -- -D warnings`
passed. All temporary measurement and test directories were verified absent.
No native executable, proprietary identity/payload fixture, or platform
state mutation was used. This removes a concrete File index admission
blocker, not the complete recovery of unclassified first-publication states.
