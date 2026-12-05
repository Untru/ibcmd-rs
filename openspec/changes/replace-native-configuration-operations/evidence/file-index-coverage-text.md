# File index text components in the complete public Coverage configurations

The pinned combined Coverage CFs for 8.3.27.2214 and 8.5.1.1529 were
created, loaded, applied and applied again by the native platform as
independent oracles under both `en_US_POSIX` and `ru_RU`. The complete
applied and repeated 1CD snapshots were retained read-only. The old
FileDB verifier failed on 13 tables on 8.3.27 and 15 on 8.5.1 in each
locale: FILES contained a braced service filename, and the exchange-plan
self-node records contained legitimate empty indexed code/description values.

Independent leaf decoding established the complete composite key, including
the identity and padding, for each live node record and FILES record. The
braces have primary bytes `28 3f 24`/`28 3f 26` in POSIX and
`0a b7`/`0a b9` in Russian. An empty text component is exactly `01 00`,
then the next component starts immediately. These are format observations
on generated public fixtures, not rules keyed on application object names.

The focused tests failed before the fix: unknown `{`; a legitimate empty
ordinary string was rejected by the FILENAME-only guard; and a 65-character
ordinary string lost part of its secondary key. Both callers now append one
complete measured text sort value using the same codec. The ordinary field
uses its declared capacity rather than FILENAME's length limit; all secondary
runs and subsequent components are preserved. CONFIG's nonempty FILENAME
and physical 392-byte key validation remain unchanged. Other unmeasured
characters and layouts still fail closed. A write/reopen test covers empty,
braced, 65- and 130-character values and verifies the exact backup.

Full native-snapshot readback with the corrected FileDB library:

| Profile | Tables | Index descriptors | Index entries | Old failing tables | New failing tables |
| --- | ---: | ---: | ---: | ---: | ---: |
| 8.3.27.2214 | 411 | 1,147 | 2,647 | 13 | 0 |
| 8.5.1.1529 | 428 | 1,194 | 4,423 | 15 | 0 |

The numbers hold for each locale and each of the two post-apply states:
eight read-only checks, all with zero row-read or index-key failures and
each with identical input SHA-256 before and after the check. The new
reader has no platform dependency. This verifies records and physical key
encoding on full **native-produced** snapshots; it does not claim that
the tool generates those entire configurations, or that arbitrary
Unicode collation and every populated physical migration are supported.

Validation: `cargo test --locked -p ibcmd-filedb` (74 tests passed: 41
unit, 10 general-table, 16 native-file, 7 Windows snapshot), `cargo
clippy --locked -p ibcmd-filedb --all-targets -- -D warnings`, and `cargo
fmt -p ibcmd-filedb -- --check` passed. Raw synthetic fixture index
measurement and readback receipt SHA-256, retained in the lab:

- POSIX measurement: `28e18610dfb37e0345559ff564437cd3b97357b517256933321796c621c7b153`.
- Russian measurement: `0472e6fe92c4154faca088d65d46278c8dcda8fc7d428a89831a53e96484a0c1`.
- Full corrected readback (descriptor/entry counts separate): `9ae11846be5ef9ad01cd82e508c2e2c2ad5e3b975a6250f9498d8f74f3e1d2b6`.

The first receipt labelled the count of verified entries as indexes; the
second explicitly counts both and supersedes that label. Task 4a and the
full #817 acceptance matrix remain open.
