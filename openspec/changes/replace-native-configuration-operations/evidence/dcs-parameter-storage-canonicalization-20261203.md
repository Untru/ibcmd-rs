# DCS standard parameter storage and import canonicalization — 2026-12-03

Refs #817, #597. The public Coverage configurations already contain the
affected DCS structures: `corpus-english-composition`,
`corpus-english-parameter-contexts`, `corpus-structured-composition-contexts`,
and `corpus-nested-composition-contexts`. The fixture source is retained;
no coverage baseline or vendor snapshot was changed.

## Native rule and independent diagnosis

The actual 8.3.27.2214 PostgreSQL XML-import oracle showed 40 different
decompressed DCS frames. A namespace-aware walk found exactly 1,000 text
differences, all in the standard parameter keys in appearance, input and
output parameter containers. No additional XML attributes, child structure,
user data parameter names or values differed. Independently converting only
those keys with the existing 69-pair vocabulary and recalculating the binary
frame lengths reproduced the entire native plaintext of **40/40** frames.

The compact native File control combined the four existing public sets into
39 DCS schema templates (descriptor IDs rekeyed to avoid the duplicate donor
identity). Each infobase was 3.51 MiB. The English-spelled input was submitted
unaltered under both configuration ScriptVariant settings and with matched
English/Russian process and database locales. There were four cases per
installed build (8.3.27.2214 and 8.5.1.1529). All cases succeeded. Each stored
frame used the Russian standard vocabulary (69 keys, 999 occurrences per
configuration), independent of the script variant and locale. For each build,
all 39 staged and applied frames were byte-identical between all four cases.
The exported keys use the configuration's ScriptVariant, as #597 measured.

On 8.5.1.1529 the older public 2.21 source's three empty standard appearance
`v8ui:Picture` values are written as native readable empty Picture values.
The namespace URI actually changes (not merely the alias). The existing
platform-specific policy selects that representation. No nonempty picture
reference, arbitrary value, extra attribute or unrelated namespace earns
source equivalence.

## Failing first and implementation

`english_standard_parameter_source_matches_native_fresh_storage` first failed
for the existing 8.3.27.2214 public input: compiled plaintext SHA-256
`f7b9bdbced81ed91f006c211f3b64f7bfe5376a819b849341b7e2e6018cba209`, expected
native `d512753465830699abe6979a1840fcac6d618423735d039a76d04594447074d2`.
The regression holds the complete native frame hashes for both build inputs.

`a932d21e5e3f4849c865940ea2d65d5d20a8cffe` canonicalizes fresh schema keys
to native storage spelling using the inverse of the existing schema-owned
vocabulary. The export route is unchanged; the compiler's round-trip check
uses the same measurable storage spelling. Historical CF/stored records
continue to be read without rewriting their contents.

The same-source CLI experiment on that commit independently refused six of
eight cases before writing ConfigSave: there were deliberate ScriptVariant
canonicalizations and the three older empty Picture representations. On
the actual native canonical export input all eight cases already passed.
`3ed194a155c0023521b3737b110ea0b7551e9e4c` fixes the publication guard.
It obtains ScriptVariant from the hashed source `Configuration.xml`, checks
the exact schema root and qualified standard key path, and normalizes only
the expected source. The actual exported result is never normalized away.
Even the equal-hash fast path cannot authorize an incorrect noncanonical
result. A partial tree lacking the hashed root cannot authorize a rewrite.

The 2.21 empty appearance Picture rewrite additionally requires the selected
platform's readable-empty policy, an exact qualified core appearance item
with the standard Picture key, the single `xsi:type` attribute resolving to
the UI Picture QName, and an empty element with no reference/payload. Unknown
properties and other values remain under the ordinary strict comparison.

## Final compact command gate

The final iter binary identifies commit `3ed194a155c0023521b3737b110ea0b7551e9e4c`,
`dirty=false`, executable SHA-256
`da21a466d2a31cb0f172339896781fc9fdb7e25bf32ea5e4c9532058c9c779bd`.
The candidate used only own `infobase create`, `config import`, `config apply`,
`config export` on disposable File infobases, with platform/native discovery
environment removed (`PATH` empty). The independently captured native
snapshots are the oracle, not a candidate operation. No command disables
verification or force-admits a partial import.

| Input route | Cases | Complete plaintext frames (stage + applied) | DCS export bytes |
| --- | ---: | ---: | ---: |
| Original, including deliberate native source normalization | 8/8 | 624/624 | 312/312 |
| Native canonical exported XML | 8/8 | 624/624 | 312/312 |
| Total | 16/16 | 1,248/1,248 | 624/624 |

Candidate databases were 3.48–3.52 MiB. In every run the complete output
tree had 82 files, 81 byte-identical and the generation-bearing
`ConfigDumpInfo.xml` independently different; no missing or extra files.

Immutable aggregate SHA-256 receipts:

- Native compact oracle: `d7dd09efb487b1b338c23523c4c06b647f8b7b567ea1b65c71f0cbb51f6ad71e`.
- Original source candidate matrix: `33bcddf2b797e8b21309c7c0d254b741c57f4fcabb6236f3771f58731ffb4cf1`.
- Native canonical source candidate matrix: `e3cfffab01bfcc9889a39fc23bcb9e7eb96819e19a910ade61d7af9d419c6cbd`.
- Initial PG27 DCS frame classification: `798bb782fc58b2fff35d91536d49d01d156e4925fc4ae04a00da0291b878840c`.
- Independent namespace-scoped inverse frame proof: `c86c8ca89d04ef454fa1a01586aa274d198acc18af77e73d3d2fadbf0627f481`.

## Actual current Coverage PostgreSQL gate

After the compact tests, one complete current public Coverage XML cycle on
8.3.27.2214 PostgreSQL was run with the same sealed candidate. The genuine
native SQL XML-import oracle had been captured independently from the exact
same fixture source. Both the source tree manifest and immutable staged/
applied row receipts were verified before comparing the independently
decompressed frames. The actual candidate completed create, import, apply,
export, repeat-apply and repeat-export; its owned disposable database was
dropped and verified absent.

| Measure | Result |
| --- | ---: |
| Native/candidate framed DCS row keys | 40/40 |
| Complete staged decompressed DCS frame bytes | 40/40 |
| Complete applied decompressed DCS frame bytes | 40/40 |
| Native/candidate exported DCS Template.xml bytes | 40/40 |

All 40 initially different DCS frames are now exact. This measurement is
specific to the DCS cohort and does not claim equality of unrelated SQL
service records, descriptors or generated identifiers. No additional full
typical-configuration run was required.

- Native SQL XML oracle index SHA-256: `27367dd85e02c07f1ebfc4b3befd7c0924fb4e74cd1b05b2227ac990a5e7742b`.
- Final Coverage candidate lifecycle index: `50e413a207bf26b38661c68603f0681afb35aa50156a91f43c8337d3d98c346e`.
- Final Coverage DCS raw/byte comparison receipt: `7cdbe46a4be92082ff6773aa7ad2e86aae09ee2a3900af4defc48d2e2e05c2ae`.

## Local verification

- The exact golden test failed first and passed after the storage fix on
  both public input builds.
- `cargo test --locked -p ibcmd-compiler --lib`: 170 passed, 0 failed.
- `cargo test --locked -p ibcmd-schema -p ibcmd-xml`: schema 138 passed;
  XML 377 + 8 + 3 passed, 2 existing ignored, 0 failed. After the second
  commit `cargo test --locked -p ibcmd-xml --lib dcs_parameters::`: 7 passed,
  0 failed including strict configuration and picture qualification tests.
- `cargo clippy --locked -p ibcmd-compiler -p ibcmd-xml -p ibcmd-schema
  --all-targets -- -D warnings` passed for the first change; schema and XML
  clippy passed again for admission. `cargo fmt --all` and physical-adapter
  guard passed; no baseline additions.
- The root stage-guard regression also makes the exact wrong script spelling,
  user name/value modification and uncaptured configuration context negative
  cases. The final command gate above exercises the actual publication path;
  the merged root unit and CI suites remain the integrated review gate.
