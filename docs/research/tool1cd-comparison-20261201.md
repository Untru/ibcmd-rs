# tool1cd comparison and ICU name-key measurement — 2026-12-01

Research for [#525](https://github.com/Untru/ibcmd-rs/issues/525). This change
documents source comparisons and a small synthetic measurement. It changes no
product behavior and introduces no dependency, copied upstream implementation,
upstream fixture, or ICU binary.

## Scope and immutable inputs

- ibcmd-rs: [`39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54`][ours]. The measured
  `index.rs` Git blob is `e27c7bf6f4fae613fb3617b901c676810e8b15d5`;
  `record.rs` is `bb91b35e5084aa737188cdf050656dfda1ca406c`.
- tool1cd: [`7c4b91cb7a7bb48a32be00b9f32afe740dada6e1`][theirs], the public
  repository's master when inspected. Its commit is dated 2017-04-07. That date
  alone does not establish the maintenance status of other forks or releases.
  Source review used original Git blobs, decoding CP1251 files for inspection;
  line references below refer to the original pinned files.
- Runtime: already installed Windows x64 ICU DLLs from platform 8.5.1.1150.
  `u_getVersion_46` returned **4.6.1.0**; file versions are **4.6.1.26**.
  This identifies the measured platform build, rather than every distribution
  carrying the ICU 4.6 name. No platform process or infobase was opened.
- The comparison did **not** compile or execute tool1cd. Its ICU call sequence
  was inspected, and the corresponding existing ICU C API was called directly.
  No native apply, complete composite index, B-tree writer, corruption repair,
  application corpus, or full CI run is claimed by this research.

## Claim → both implementations → finding

“Agrees” below means the inspected structural rule agrees. It does not mean
the two programs passed a shared file mutation test.

| Claim | ibcmd-rs primary source | tool1cd primary source | Finding and boundary |
|---|---|---|---|
| File header and supported versions | [signature/version/page geometry][i-pager] | [version dispatch and geometry][t-version] | Signature and 8.3.8 page-size source agree. ibcmd-rs accepts only **8.3.8.0** and validates power-of-two pages 4096–65536. tool1cd dispatches six named formats from 8.0.3.0 through 8.3.8.0, rather than every intermediate version. Its 8.0.3/8.0.5 paths are read-only; other write paths depend on build flags and monopoly mode. A platform release number such as 8.5 is not the file-format version. |
| 8.3.8 object header and two-level addressing | [object signature, FAT levels and bounds][i-object] | [8.3.8 object header and FAT selection][t-object] | Agrees on `FD1C`, length, direct data pages versus second-level page lists. ibcmd-rs explicitly bounds supported FAT levels and allocation budgets. This is a source comparison, not a proof that every damaged object is handled identically. |
| Blob geometry and free chain | [256/250 geometry, chain checks and builder][i-blob] | [blob allocator/write chain][t-blob] | Agrees on 256-byte blocks, `u32` next, `u16` length, 250-byte payload and free head at object offset zero. tool1cd consumes/reuses blocks incrementally; our builder rebuilds consecutive chains and links its unused tail. Byte-for-byte allocator layout equivalence is not expected from this agreement. |
| Index page and leaf fields | [header description and decoder][i-index-header] | [branch/leaf header structs][t-index-header] | Agrees on root/leaf flags, sibling fields and packed record/prefix/suffix fields. tool1cd explicitly distinguishes page numbers in 8.3.8 from byte offsets in older formats. No old-format support follows for ibcmd-rs. |
| Leaf prefix compression is safe to copy unchanged | [writer caps shared prefix at the previous significant key][i-prefix] | [writer compares the full previous key][t-prefix] | **Differs.** Our cap excludes the previous key's trailing zeros; tool1cd's inspected loop compares up to the full key length. The code is an independent clue, not authority to remove our measured restriction. A minimized repeated-name/multipart deletion and native apply experiment is needed before changing either invariant. |
| Generic table descriptions versus the CONFIG writer | [field model][i-fields], [seven-field writer guard][i-config] | [field types][t-fields], [schema-driven field construction][t-table] | Both parse general field descriptions. Our mutation adapter intentionally requires the exact seven-field CONFIG-family layout. tool1cd also models ASCII text `T`, variable binary `VB` and a hidden version field. The proposal's “hardcoded tables” describes the writer boundary, not the absence of a generic reader model. |
| Common storage interface | [source variants][i-storage], [shared source dispatch][i-storage-dispatch] | [storage interface and adapters][t-storage] | tool1cd has directory, CF/container and CONFIG-family adapters behind `ConfigStorage`. ibcmd-rs already shares `StoredConfiguration` across rows directories, file DB and SQL; CF is not a `ConfigSource` variant. A new universal abstraction needs a concrete missing caller, not merely a similar class name. |
| The interface means every adapter can write | [copy/readback/ownership-checked table mutation][i-write] | [table adapter write stub][t-storage-write] | **Differs:** `ConfigStorageTable::writefile` returns false. The presence of low-level table writers elsewhere does not implement this adapter method. Do not describe the interface as a complete interchangeable read/write backend. |
| CONFIGSAVE/CAS are one plain table namespace | [effective CAS overlay][i-cas] | [CONFIGSAVE overlay setup][t-save], [CAS adapters][t-cas] | Both contain source-specific overlay logic; table naming alone is insufficient. tool1cd reads `deleted`/`DynamicallyUpdated` and builds file maps; our effective CAS resolver owns its own precedence rules. Full dynamic-update/deletion/extension precedence equivalence was **not** measured. |
| V8 container block chains and writing | [streaming reader/free-page checks][i-container-read], [deterministic writer][i-container-write] | [block reader][t-container-read], [free-block/write handling][t-container-write] | Both read/write chained container blocks. tool1cd reuses free blocks in a mutable catalog; our streaming writer plans a deterministic output. Neither the issue's reference nor this review establishes common support for every container revision or identical free-page policies. |
| Typed `{...}` tree | [table-description AST][i-ast], [shared brace scanner][i-brace] | [node kinds][t-nodes], [classification/output][t-tree] | tool1cd classifies numbers, exponents, GUIDs, several binary forms and links. Our description AST is List/Text/Atom and shared scanners preserve physical slices; `ibcmd-xml`'s XML tree is a different grammar. A broader typed AST could help a proven consumer, but is not automatically a missing parser feature. No differential parser suite was run. |
| Declarative GUID/type/version knowledge | [EDT-derived schema contract][i-schema] | [MetaTree version/type entries][t-metatree], [metadata model][t-metadata] | Both separate some knowledge from traversal code, with different schemas and authorities. tool1cd records version-bounded metadata descriptions; ibcmd-rs uses its inspected EDT-derived policies. No complete GUID/type coverage comparison or MetaTree fixture import was performed. |
| Page map and recovery | [owned-page and alias protection][i-write] | [page categories][t-pagemap], [lost-object scan][t-lost] | Useful invariant checklist, with an important limit: the inspected `find_lost_objects` scans the older eight-byte `SIG_OBJ`; the 8.3.8 object reader uses `FD1C`. It is guarded out of `PublicRelease`. A recovery function name proves neither current-format repair nor safe recovery. Our checked mutation path is not a repair facility. |
| Depot, supplier configuration and TREF knowledge | [filedb supported table set][i-tables] | [depot table detection][t-depot-tables], [versions 3/5/6/7][t-depot], [supplier discovery][t-supplier], [TREF replacement][t-tref] | These are concrete upstream research entry points beyond our CONFIG-family adapter. No corresponding general depot/TREF writer is established by our table set. No upstream routine was executed or adopted; destructive reconstruction/replacement would need independent format and round-trip evidence. |
| Locale/version/case mapping | [two admitted locale formulas][i-formula] | [version dispatch and strength selection][t-icu] | tool1cd maps 8.1→ICU 3.4, 8.2.0→4.0, and 8.2.14/8.3.8→4.6. Case-insensitive selects SECONDARY; case-sensitive selects TERTIARY. Older enum values do not all have an ICU branch. ibcmd-rs writes only the two measured locale profiles and ASCII name alphabet. Real measurements and remaining gaps follow. |

The upstream ICU implementation itself is [excluded by `PublicRelease`][t-icu-guard],
and `delic` removes the 3.4/4.0 paths. Source availability therefore does not
establish that an arbitrary distributed tool1cd binary contains these routines.
The string-field caller also [trims trailing spaces, handles null/empty values
and caps returned lengths][t-field-key]; the synthetic name-component probe
below does not exercise that complete field/composite-key path.

## ICU measurement

The self-authored [Rust adapter](tool1cd-icu-probe/manual_key.rs) calls the
actual public `ibcmd_filedb::index::config_key` API. It does not port the
formula. The [Python driver](tool1cd-icu-probe/compare_icu46.py) uses only the
standard library and calls `ucol_open_46`, `ucol_setStrength_46(1)` and
`ucol_getSortKey_46`. SECONDARY is 1 in the pinned [ICU header][t-strength].
It asserts the selected strength, uses two-pass buffer sizing, supplies an
explicit UTF-16 code-unit length, and checks the returned terminal zero.

For each admitted full 392-byte CONFIG key it compares bytes through the
first `00` **inclusive** with ICU's name sort key. The later packed PARTNO and
zero padding are recorded but are not compared with tool1cd. Several PARTNO
values deliberately repeat the same name component; those are cases, not new
distinct names. No B-tree page is generated by this probe.

| Runtime / requested locale | Cases | Our admitted name keys | Equal name components | Differences | Our refusals |
|---|---:|---:|---:|---:|---:|
| ICU 4.6.1.0 / `en_US_POSIX` | 4,859 | 4,848 | **4,848** | **0** | 11 names |
| ICU 4.6.1.0 / `ru_RU` | 4,859 | 4,848 | **4,848** | **0** | 11 names |
| ICU 4.6.1.0 / `en_US`, `de_DE`, `tr_TR`, `ru`, `zz_ZZ` | 70 total | 0 | N/A | N/A | **70 locale refusals** |
| ICU 3.4 | **NOT RUN** | — | — | — | No matching local runtime found in the scoped inventory |
| ICU 4.0 | **NOT RUN** | — | — | — | Same runtime blocker |

Totals: **9,788 cases**, **9,696 equal admitted name components**, **22
rejected-name cases** and **70 unsupported-locale cases**. The latter two
groups are not equality passes. There are **4,839 distinct admitted names**
per supported locale plus nine repeated-name cases with different PARTNO.

The generated input covers all 66 admitted single characters and all 4,356
ordered two-character combinations; ten repeated/mixed stems at every length
1–43; and public synthetic names (`root`, `version`, `versions`, CAS-style
names, zero GUID with/without a part suffix). Longer names are samples, not
exhaustive coverage of the allowed language. Rejection cases include empty,
44-character, whitespace, non-ASCII Latin/Cyrillic/CJK/emoji and unadmitted
punctuation. `ru_RU` admission does **not** imply Cyrillic name admission.

Some measured examples (hex includes the terminal `00`):

| Requested locale | Name | ICU 4.6 name key | Our outcome |
|---|---|---|---|
| `en_US_POSIX` | `root` | `283f1b283f18283f18283f1d010800` | Equal |
| `ru_RU` | `root` | `4943434d010800` | Equal |
| `de_DE` | `root` | `4943434d010800` | Refused locale |
| `tr_TR` | `I` | `3651010500` | Refused locale |
| `tr_TR` | `i` | `37010500` | Refused locale |
| `zz_ZZ` | `root` | `4943434d010800` | Refused locale; ICU fell back to `ru` |

The Turkish example shows why matching a few shared Latin strings is not a
locale admission rule. ICU returned real keys for additional locales, but no
native 1CD index was measured in those locales here. In particular, do not
generalize the `ru_RU` formula to `de_DE` or equate `en_US` with `en_US_POSIX`.

The receipt also records ICU locale resolution. `en_US_POSIX` opened with
status 0 and actual locale `en_US_POSIX`; `ru_RU` returned warning -128 with
actual `ru` and valid `ru_RU`. `en_US` returned -127 (actual `root`); `de_DE`
and `tr_TR` returned -128 (actual `de` and `tr`); `ru` returned 0; unknown
`zz_ZZ` returned -128 and resolved to `ru`/`ru_RU` on this host. ICU's
[success predicate includes non-positive warnings][t-success], which
[tool1cd accepts][t-icu]. A non-failing `ucol_open` therefore does not prove
that the requested locale was available without fallback. Host/default-locale
dependence must be checked before adding any runtime-backed locale policy.

### Runtime and reproduction identity

| DLL | SHA-256 |
|---|---|
| `icudt46.dll` | `3482e79b3f048eac70b6b77ff20b3c86b67966351ae328913e49ddfcd421d22c` |
| `icuuc46.dll` | `1c0ee84e13a45ef034c475291465e9dbba0044dd1967b553a730a0b5c94143b7` |
| `icuin46.dll` | `fc77a39d08b2df6d36752d9cc583ad9c2976467f6eded45e51c136e57067189a` |

All three are x64 (`IMAGE_FILE_MACHINE_AMD64`). Collator version bytes were
`58,0,0,48` for the two admitted locale requests; UCA version was `6,0,0,0`.
The [machine-readable receipt](tool1cd-icu-probe/icu46-result.json) contains
locale metadata, sample results and hashes of the complete synthetic inputs,
full per-case results, manual output and measured executables.

The run linked an already built project rlib whose product source blobs are
identical to the pinned base. Rust was `1.95.0 (59807616e 2026-04-14)`, host
`x86_64-pc-windows-msvc`; Python was 3.13. A second run using the committed
argument-driven Python driver reproduced the complete result JSON byte for
byte. No new Cargo build or dependency fetch was needed for this research.

To reproduce on a Windows x64 host with an **existing** matching runtime,
use the pinned source and Rust toolchain. A fresh isolated build can supply
the rlib; the recorded run reused an existing one. Set the paths to private
lab directories and the exact produced rlib, then run:

```powershell
# Optional when no matching, provenance-verified rlib already exists:
cargo build --locked -p ibcmd-filedb --target-dir $LabTarget

rustc --edition=2024 docs/research/tool1cd-icu-probe/manual_key.rs `
  --extern "ibcmd_filedb=$Rlib" -L "dependency=$LabTarget/debug/deps" `
  -o "$Lab/manual_key.exe"
python docs/research/tool1cd-icu-probe/compare_icu46.py `
  --icu-bin $ExistingIcu46Bin --manual-exe "$Lab/manual_key.exe" `
  --output-dir "$Lab/results"
```

The driver writes synthetic inputs, full manual output and per-case JSON to
the specified lab directory. Inspect `different`, refusals and locale warnings;
it is a research recorder, not a required product test gate. The DLLs are not
distributed with this document. A different runtime hash is a new measurement.
The scoped inventory checked installed 1C version bin directories and PATH
tools; no ICU 3.4/4.0 DLL, `uconv` or `icuinfo` was found there. Upstream
headers/import files are not executable comparison evidence. No claim of an
exhaustive machine-wide search or of ICU 3.4/4.0 equivalence is made.

## Source licensing facts and reuse boundary

At the pinned [repository tree][theirs], no root `LICENSE`, `COPYING`,
`NOTICE` or equivalent project-wide permission file was found. This does
**not** mean there are no licenses anywhere: the bundled ICU directories
[3.4][t-license34], [4.0][t-license40] and [4.6][t-license46] contain their
own notices, and an [Abbrevia unit][t-abbrevia] carries MPL 1.1 terms.
Those component notices do not establish a grant for the tool1cd core or
`MetaTree.txt`. These are repository observations, not legal advice.

This review publishes links, independently written analysis, synthetic test
inputs/results and self-authored adapters. It adopts no tool1cd source,
MetaTree data, bundled headers, libraries or DLLs. Optional MetaTree fixtures
from the proposal were not imported. Any future material reuse needs its own
provenance and permission review; a behavioral agreement is not a license.

## Narrow follow-ups and risks

| Priority / risk | Concrete next experiment | Acceptance before changing behavior |
|---|---|---|
| P1 / high: extending writable locales | For one requested locale, measure clean synthetic native 1CD index keys on the exact platform build; record ICU actual/valid locale, warnings and version/hash. Include Turkish I variants, accents, case, punctuation, lengths and multipart rows. | Every complete CONFIG key and native read/apply round trip agree; unsupported/fallback locale policy remains explicit. This document removes no refusal. |
| P1 / high: prefix compression | Minimize two adjacent padded keys with a long shared prefix, then delete/reinsert multipart entries on a disposable native DB. Compare the significant-prefix limit and leaf sibling/parent invariants. | A failing-first synthetic coverage case and native outcome explain the difference before any writer change. Upstream's full-key prefix loop is not sufficient evidence. |
| P2 / medium: legacy ICU branches | Obtain an authorized existing/runtime environment for ICU 3.4 and 4.0; hash it and repeat the same generated inputs at SECONDARY with explicit locale metadata. | Actual per-version results, not headers or a modern ICU substitute. Legacy file-format support needs separate evidence even if keys agree. **Currently NOT RUN.** |
| P2 / medium: page ownership diagnostics | Derive clean synthetic cycle, alias, unreachable-page and malformed-length cases from the inspected page categories; distinguish 8.0 and 8.3.8 signatures. | Checked refusal before publication; no recovery write path implied. Then decide whether a diagnostic report has a real user need. |
| P2 / medium: storage precedence | Build a small synthetic CONFIG/CONFIGSAVE/CAS matrix with deletions, dynamic updates and conflicting names, and trace both read views. | Explicit precedence and rejection results; separate read and write capabilities. No universal interface redesign until a caller needs it. |
| P3 / medium: grammar and metadata knowledge | Design independent public GUID-free `{...}` cases for doubled quotes, exponent atoms, GUID-shaped atoms, binary markers, nesting and malformed input. Review one metadata-version fact against EDT/native output. | Differential parser findings and independent schema evidence; no MetaTree copying or automatic authority transfer. |
| P3 / high: depot/supplier/TREF | Start a separate read-only schema inventory using a disposable empty/synthetic repository, pinned platform and explicit depot version. | Reproducible reader facts and version bounds before proposing repair, replacement or depot writes. |

## Original acceptance coverage

| Requested deliverable | Result |
|---|---|
| Claim → ibcmd-rs → tool1cd → agrees/differs with file/line links | **Delivered** above at both immutable source pins, with static-versus-runtime limits. |
| Does the current formula reproduce ICU keys? | **Measured YES for the name component in 4,848 admitted cases per locale on the recorded ICU 4.6 runtime**, with zero differences. No complete composite/B-tree/native-write verdict. |
| What does ICU produce in unmeasured locales, and what can be relaxed? | **Measured exploratory keys and warnings for five additional locale requests**; our API refuses all 70 cases. No write limitation can be removed from these probes alone. Native database/index evidence remains a follow-up. |
| ICU 3.4/4.0 verification | **NOT RUN**, matching runtimes unavailable in the scoped preinstalled inventory. Source mapping is established; runtime equivalence is unresolved. |
| Risk-rated task candidates without behavior changes | **Delivered** above. No behavior change or new dependency in this review. |
| Optional MetaTree parser fixtures | **Not adopted**; not required for the comparison, and no project-wide material reuse grant was established. |

This is a bounded research deliverable for the existing 8.3.8/ICU 4.6 path.
It does not mark the issue closed or declare the deferred legacy/native
experiments complete.

[ours]: https://github.com/Untru/ibcmd-rs/tree/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54
[theirs]: https://github.com/jjzhang166/tool1cd/tree/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1
[i-pager]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/pager.rs#L60-L89
[t-version]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L7700-L7778
[i-object]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/object.rs#L1-L126
[t-object]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L537-L589
[i-blob]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/blob.rs#L1-L117
[t-blob]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L6600-L6649
[i-index-header]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/index.rs#L1-L23
[t-index-header]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.h#L306-L327
[i-prefix]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/index.rs#L288-L312
[t-prefix]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L2368-L2395
[i-fields]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/descr.rs#L145-L202
[i-config]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/config.rs#L1-L65
[t-fields]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.h#L214-L228
[t-table]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L4503-L4592
[i-storage]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/src/stored_objects.rs#L78-L95
[i-storage-dispatch]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/src/stored_objects.rs#L1068-L1081
[t-storage]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ConfigStorage.h#L28-L158
[i-write]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/lib.rs#L679-L753
[t-storage-write]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ConfigStorage.cpp#L475-L478
[i-cas]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-dump/src/mssql_dump/cas.rs#L347-L415
[t-save]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ConfigStorage.cpp#L735-L815
[t-cas]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ConfigStorage.cpp#L981-L1165
[i-container-read]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-v8/src/reader.rs#L682-L744
[i-container-write]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-v8/src/writer.rs#L93-L132
[t-container-read]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/APIcfBase.cpp#L56-L105
[t-container-write]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/APIcfBase.cpp#L1240-L1318
[i-ast]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/descr.rs#L29-L34
[i-brace]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-1c-text/src/brace_list.rs#L1-L22
[t-nodes]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/NodeTypes.h#L8-L22
[t-tree]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Parse_tree.cpp#L185-L245
[i-schema]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-schema/src/lib.rs#L1-L12
[t-metatree]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/MetaTree.txt#L1-L25
[t-metadata]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/MetaData.h#L107-L173
[t-pagemap]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.h#L755-L785
[t-lost]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L8304-L8331
[i-tables]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/lib.rs#L59-L66
[t-depot-tables]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L7896-L7912
[t-depot]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L10074-L10116
[t-supplier]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L8001-L8014
[t-tref]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L9567-L9631
[i-formula]: https://github.com/Untru/ibcmd-rs/blob/39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54/crates/ibcmd-filedb/src/index.rs#L45-L142
[t-icu]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ICU.cpp#L57-L151
[t-icu-guard]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ICU.cpp#L5-L17
[t-field-key]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Class_1CD.cpp#L3902-L3993
[t-strength]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ICU/46/include/unicode/ucol.h#L94-L103
[t-success]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ICU/46/include/unicode/utypes.h#L830-L847
[t-license34]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ICU/34/license.html#L9-L38
[t-license40]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ICU/40/license.html#L9-L38
[t-license46]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/ICU/46/license.html#L9-L38
[t-abbrevia]: https://github.com/jjzhang166/tool1cd/blob/7c4b91cb7a7bb48a32be00b9f32afe740dada6e1/Abbrevia/AbArcTyp.pas#L1-L24
