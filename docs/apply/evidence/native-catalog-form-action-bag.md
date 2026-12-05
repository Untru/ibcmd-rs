# Catalog form root object-action defaults (#817)

Measurement date: 2026-12-03. This is an XML **import writer** parity
correction, distinct from the exported XML comparison and from loading a
precompiled CF. A native executable provides only the independent oracle;
candidate imports, publication and exports are native-free.

## Why the old writer differs

The current public Coverage source is pinned at
`5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`. Actual native PostgreSQL XML
import/apply on 8.3.27.2214 agrees with the former candidate's exported
form documents but not with all stored form bodies. The exact same-source
native SQL oracle index SHA-256 is
`27367dd85e02c07f1ebfc4b3befd7c0924fb4e74cd1b05b2227ac990a5e7742b`.
Decoded comparison, not raw compressed-byte equivalence, isolates the
dominant property-bag difference:

* 401 ordinary `CatalogObject` main-attribute forms receive three extra
  entries from the candidate (count 1 becomes 4): key 24 `{"B",0}`,
  key 25 `{"U"}`, and key 26 `{"B",1}`.
* 342 of those forms differ only in these three entries, with the rest of
  the decoded brace tree equal including decoded Base64 payloads; 59 have
  additional independent field differences. These are not per-object
  exceptions.
* 21 actual native forms materialize all three entries even when the
  direct `AutoFillCheck` setting is the normal default.

Reference census and form-detail classification SHA-256:
`7b284514ec166e674a0d51573e92c97ff81aa779da3c44cad3c393aa32233b67`,
`a6b8178649416befd638687837ece258c959f712baac45e1705a680308adf130`.

## Compact causal controls (both exact builds)

Two clean-room compact source cohorts use the existing generated public
Coverage Catalog/form donors, not an application object or raw blob.
Each cohort contains 10 controlled variants on each of 8.3.27.2214 and
8.5.1.1529. The native staged and applied root layouts agree on their
counted property entries:

| XML fact (ordinary declared CatalogObject main attribute) | Optional entries 24/25/26 |
|---|---|
| Picture or empty form item list | absent |
| Button with `CommandName` omitted | absent |
| Button with explicit zero or named CommandName | present |
| Nested button, same command-link variants | follows presence of link |
| Any actual root or child event link, including an event without a module | present |
| Empty Events collection, module alone, unlinked Commands declarations | absent |
| Explicit AutoFillCheck=false | direct field becomes 0; optional entries still follow action links |

The measured platform builds use root revisions 50 and 59 respectively.
Their direct XML-import rule is the same; a previously saved 8.5.1 CF can
carry a different property-bag representation. Thus the existing catalog
folders/items property key is not dropped based on the CF representation.
Compact native-oracle indexes:
`aa9beb2d4ac4ffdc398657bfb01e160ef489aaeba8f3809238b86e17f719a821`,
`6d3b58e5c4b53c8e5e93b785252cd17e3b2fe5662601047ae9ed33fe7166bf88`.

The typed XML-action predicate also classifies **422/422** actual native
Coverage CatalogObject forms, with zero counterexamples (21 materialized,
401 omitted). Full source-predicate receipt SHA-256:
`bb172513fbe75bb74463060f67793a55c08009563e4c11e995e8e492f772b395`.

The schema-owned defaults are applied only for this measured declared
main-attribute class. The writer walks typed root events and nested
control event/command links, not source names or module text. Existing
other object classes and undeclared/adopted main-attribute routing are
preserved. The already typed direct `AutoFillCheck` field and the
folders/items entry are untouched.

## Red/green gates and exact candidate measurement

The new permanent generated test at
`7f9092ebf5e57b326f025a8620aad561c31ec8df` fails before the implementation:
actual keys `[0,24,25,26]`, expected `[0]` for an unlinked form. Red log
SHA-256 `d5dc17af5937fb375b41c3f417d7abe46a49f74b172b4e8b4892e3bade4b5d23`.
Fixed implementation `5e13d78af3af6dcf55eebea252c07ce0ed0af0a7`, embedded
clean build identity and sealed iter executable SHA-256
`bf9d1d92772317008cbdf433fce6afcb7753e95f11b7599db3b07af5563afd60`.

- `cargo xtask affected --base 1040ff078385aceb1242199188f7a23229db2f14`
  identifies the two crates and integration coverage.
- `cargo test --locked -p ibcmd-form-schema --lib`: 35 passed; log
  `c1e6360a7de551697e2f316d3310d5f00011a0204fe9ad57e600dd1d74e9bb7f`.
- `cargo test --locked -p ibcmd-form-writer --lib`: 71 passed, one existing
  ignored; log `b84478defaa97249d7b4d7114731f89e0c153c128f4e6caaf33b82f1a309ec11`.
- Affected two-crate all-target Clippy with `-D warnings` passed; log
  `a26adb8762d39636a7f4214c5e54b826bc8121b7128541975be881d03077630c`.
- Physical adapter policy and self-tests pass without baseline changes.

Four deliberately noncanonical XML spellings (missing button command
property, missing folders/items property, empty Events collection) are
valid native import controls but rejected by the existing candidate's
strict source readback guard. All are retained in the unit controls;
the verification gate is not disabled. For live same-input candidate
acceptance, a fresh compact native reference combines the remaining 16
canonical controls for each profile. Its oracle-index SHA-256 is
`7402b257f0c47d15f2ae24ef056802fa05e87300cebcb5ffbb3af0b7fc01f03d`.

Both exact candidates perform the real CLI create/import/apply/export
on separately created disposable File infobases, with normal
verification. At both staged and applied boundaries:

| Profile | Former bag exact | Fixed bag exact | Fixed direct AutoFillCheck/revision exact | Entire decoded brace-tree exact, before → after |
|---|---:|---:|---:|---:|
| 8.3.27.2214 | 10/16 | 16/16 | 16/16 | 9/16 → 15/16 |
| 8.5.1.1529 | 10/16 | 16/16 | 16/16 | 8/16 → 11/16 |

The prior candidate receipt-index SHA-256 is
`3ecc93b808c7c919c98c5d6ab81e0399dd5a193ab96eeb270d955d94bbbd6842`;
the corrected candidate receipt-index SHA-256 is
`09a03e21aab58080b5b1037dd6e6add184e01770a547ce8c1015374967cc4b8d`.
This isolates agreement of the measured property-bag fields; the
remaining independent raw-body differences are not declared fixed.

## Full same-input native SQL XML comparison after the correction

The sealed fixed candidate independently creates a fresh PostgreSQL
infobase on 8.3.27.2214, imports the exact current Coverage XML tree,
applies, exports, repeats, and drops the owned disposable database.
All retained receipt, step, raw snapshot and source-tree hashes were
checked against the original actual native SQL XML oracle. The
results are identical at staged and applied boundaries:

| Scope | Former candidate | Fixed candidate |
|---|---:|---:|
| Complete CatalogObject property bag | 21/422 | 422/422 |
| Complete decoded CatalogObject form tree | 21/422 | 363/422 |
| Dominant three-extra-entries-only class, complete decoded tree | 0/342 | 342/342 |
| Other CatalogObject forms with independent differences, bag exact | 0/59 | 59/59 |
| CatalogObject direct AutoFillCheck and root revision | 422/422 | 422/422 |
| Property bags of all other measured form roots unchanged by fix | — | 508/508 |

The XML export has **930/930** managed Form.xml documents byte-exact
with the actual native XML-import SQL reference. The full export still
has 2626/2627 file bytes equal, with only the independently identified
ConfigDumpInfo discrepancy; no form difference is introduced. Repeated
application preserves the exact state and the disposable target is
dropped. Evidence:

- fixed full candidate index SHA-256
  `b9d57d4acef2b18f815063db22114608e5f312420d3970af941c1caff10b97ed`;
- full bag/body/source export comparison aggregate SHA-256
  `5c0620fc44dd8746264545eeea1c2aa33058663279fa4104b7066a41b8b84f26`.

This closes the measured extra-root-entries class. The 59 forms with
other raw position/field differences and unrelated service/body formats
are explicitly outside this claim.

The same sealed CLI also executes the exact product commands from
`coverage_corpus::combined_managed_forms_match_native_both_profiles`
against the pinned public fixture: export the native CF, independently
bootstrap the XML tree to a new CF, and export that CF without the native
platform. Both routes have byte-equal managed forms on both profiles:
930/930 on 8.3.27.2214 and 1794/1794 on 8.5.1.1529. The manual equivalent
of this targeted combined gate is bound by receipt SHA-256
`2cc0ffb8b2f9808c0675aa90b6c079ee664ee7a28dd9b4a1f09d090577b5bf7b`.
