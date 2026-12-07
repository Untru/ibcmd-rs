# Standalone local CFE import output — #831, 2026-12-07

## Scope and evidence boundary

Own CLI spelling: `ibcmd-rs infobase config import --out=<file.cfe> <source>`
(`-o`, complete XML directory or its `Configuration.xml`). This builds a
standalone authored local extension, not an installation/activation and not
an extension selected in a database. The historical context-dependent native
extension input/output measurement is separate; there is no newly executed
native standalone command in this receipt.

The admitted source dialects are 2.20 and 2.21. If an exact platform is
given, select the measured `8.3.27.2214` or `8.5.1.1529` matching the XML;
otherwise derive the dialect from the root (not a runtime platform build).
The established empty and own-module fixture root and language adoption
descriptors may carry their authored identities. The two native empty
sources explicitly contain `CommandInterface` and `MainSectionCommandInterface`
root `PropertyState=Extended` header flags with no interface body. Preserve
only these measured empty root flags; other adopted objects, inherited
property state and unavailable main configuration references are not inferred.
Source, CFE configuration identity, nonempty maintained
Version, complete configinfo/packed SHA-1 manifest and every row must be
admitted. Reuse the existing first-install compiler and validation, with
no registry observation or main-context substitution.

An independent own render accounts for every packed row and compares the
complete authored source path census and bytes against the sealed private
source copy. Differing XML is allowed only by strict structural source
formatting, not the ordinary CF-specific import normalizations; text uses
strict UTF-8 and known BOM/CRLF equivalence, binary bytes are exact. Native
file-CFE output omits database `ConfigDumpInfo.xml`; that optional generated
input inventory is not part of the authored source. Known root Git control
files stay untouched. Unrepresented paths and unknown content refuse.

The compiler and verification use the bound private scratch payload, then
the existing `BoundSourceOutput` and guarded CFE writer exclusively publish
the verified rows. The shared archive commit correction
`5a288bf821de2f33828ebb08a68d537bcb51d4ce` adds exact temporary content
and cancellation rechecks after the source/report callback and post-link
content confirmation (see [separate receipt](guarded-bootstrap-commit-integrity-20261207.md)).
Source, output, report, File and data context are disjoint; the contexts
are neither opened nor changed. A failed supplemental report after valid
commit warns rather than removing the CFE.

## Failing-first

Merged development base `946f5db755ae85aaad9ef53bd3143b0d166b7328` joins
approved external route `fa6d0eceb3e48e5dca6cb31a15df6f80f1c21187` with
integrated ordinary-source fixes `c5348134fc3b59d57867a032317161ee8275a044`.
The exact frozen c534 CLI from its full CI run (SHA-256
`36C767B3A656E25F84D6B700CBAE3B3703969C9627AF51750AD0E95665589317`)
still refused `.cfe` (matching the old ordinary route in the merge base).
Using the existing exact CLI avoids an unnecessary second full root build.
Its hash was verified again unchanged after both runs. The disposable copy
of each retained native empty-extension source contains the root and
language under the ordinary authoring paths; each ran with empty `PATH`.

| Requested CLI profile | Configuration.xml SHA-256 | Languages/Русский.xml SHA-256 | RED |
|---|---|---|---|
| 8.3.27.2214 | `30d924f20c39da0ca2360f70ddc3a869d83942841915e56b3e2e14acc9405327` | `0315174f2f9670f39a7e91aa267be3c1d1e7c64cd2fdf7d03af2a4b5b284cb81` | exit -1, no output |
| 8.5.1.1529 | `f928d7c97551290f7c089fad964c7b45921ffd34a804a0109f2ce1f27fc974fa` | `e13b44ffa99683037dce2afd86ee847db6ac04f0e728b8ff3563f02170443819` | exit -1, no output |

Both failed exactly at `ordinary config import --out requires a .cf destination`.
The input digests and supplied scratch remained unchanged; the copied
fixtures totaled 10,359 bytes and were removed immediately. No DB created.

## Retained references

The two empty native sources are from `tests/fixtures/native-evidence/extension-empty/`
(see [extension parity](../../../../docs/extensions/parity.md)). The own-module
source variants use the public `external/test_extension/expected` and the
exact-build `external/v85_extension/test_extension` full native trees. Their
original `Version` is empty, so author only `Version=1.0.0.1` in the private
copies, preserving every other input byte; the fixture originals are immutable.
This is an authored clean-room own-module round-trip, not a claim that the
changed Version was previously exported by native. Preserve the distinction:
these are source parity and own archive readback, not proof of native
container byte identity or execution of a new CFE on a platform.

The richer retained mobile-purpose witnesses **remain refused** on both
exact candidate profiles: `extension_roots/values/input.cfe` (own reader
source, frozen native root verified) and `v85_extension/roots_values_v85`
(complete native tree). The existing compiler reports
`Configuration <UsePurposes> "MobilePlatformApplication" has no known stored code`
before publication. Do not infer any stored code. The initial positive
matrix found this on 2214; the subsequent direct 1529 probe confirmed it.
The regression suite explicitly retains both refusals and separately
exercises the supported own-module authored source above.

## Final GREEN

Rust 1.95.0, locked/offline iter root library and integration build:
`cargo test --locked --offline --profile iter -p ibcmd-rs --lib --test integration --no-default-features --no-run`.
After classifying the mobile-purpose witness, only the integration test was
rebuilt (`--test integration --no-run`); the production binary retained its
exact SHA-256 `98B87377A0AEB75927463DF4C3E9297DCF5CE1CBFACE393AF3959D6171A84E47`.
Unit binary `502706B86B60F7BAD74A9987B09CD28F99008D166FBABE1D4D540F9585AC2224`,
final integration binary `CAD8006E8411468CE82480566AE05118C800461A9373506384B160458BAB6B47`.
All focused selectors ran with empty `PATH`. The CFE CLI positive matrix
deliberately uses separate requested private temp roots and nonexistent OS
defaults, invalid but immutable File contexts and absent data paths; it
checks complete file-byte parity and preserves the prior CFE and report on
repeat. The root-only native source and authored own-module source cases
are each byte-exact on the named CLI profiles, including own module BSL.

| Candidate profile / source | Files | Source bytes | Configuration.xml SHA-256 | New CFE SHA-256 |
|---|---:|---:|---|---|
| 8.3.27.2214 native empty | 2 | 5107 | `30d924f20c39da0ca2360f70ddc3a869d83942841915e56b3e2e14acc9405327` | `a714b86d857331ec1d8dd82c232b26c386f036b754d5f857e235f5acc3bdca46` |
| 8.3.27.2214 authored own module | 4 | 6648 | `a25a1f9c018625a415fd703adcd48cae85f851dc7e3a48e939969c876ffdb7b3` | `8f614fb53df699f1948e3ec5959444dc967a971a2f8f2461d19fb68b167536e5` |
| 8.5.1.1529 native empty | 2 | 5252 | `f928d7c97551290f7c089fad964c7b45921ffd34a804a0109f2ce1f27fc974fa` | `7912c0adcfda0a9640707e42147e73a86864be9edfbd7ac1a0a4dd255f64e954` |
| 8.5.1.1529 authored own module | 4 | 6848 | `41d728d594549004769ea867a3c96217badba767656036b111cebf9badea1c80` | `62adac49eb6597e623b03b6243f0abf706802d4239219448f0a0872a43944030` |

| Focused selector | Result |
|---|---:|
| `dropin_cli::` | 34/34, including positive CFE matrix and negative mobile/contextual adoption, invalid/extra source, overlap, incompatible option/profile, empty Version, unmeasured property state/body and research cases; both new tests also passed independently |
| `dropin::import_out::tests` | 2/2 (CFE/CF commit, source and report refusal, committed output retained on late report failure) |
| `dropin::extension_save::tests::custody_refusal_before_link_and_cleanup_warning_after_link_are_distinct` | 1/1 |
| `dropin::extension_first_install::tests` | 7/7 |
| `dropin::external_package::tests` | 4/4 |
| `extension::build::tests::empty_native_extension_compiles_from_sources_without_base_rows` | 1/1 |
| `cf_bootstrap_external::dropin_combined_external_packages_preserve_frozen_native_source` | 1/1 (four retained EPF/ERF complete byte-exact cells) |

Total 50 distinct focused tests passed, in addition to the independent
common archive crate suite (40/40 and core reader 1/1 in its separate
receipt). Physical-adapter policy and its self-tests, OpenSpec 1.6.0
strict validation and formatting/diff checks passed. Full integrated CI
with independent review remains mandatory before merge.

## Resource ledger

Owned worktree `F:\ibcmd-831-cfe-import-20261207`, target
`F:\ibcmd-831-cfe-import-target-20261207`, temporary root
`F:\ibcmd-831-cfe-import-tmp-20261207`. The frozen master binary was a
read-only borrowed artifact and returned intact immediately after RED.

| Cycle | C free bytes before → after | E before → after | F before → after |
|---|---:|---:|---:|
| RED two fixture copies | 32278044672 → 32277979136 | 270561980416 → 270561980416 | 252081065984 → 252081065984 |
| Initial build (cancelled for measured root-header admission; scratch 0) | 32221888512 → 31960895488 | 270561808384 → 270559977472 | 251406143488 → 252751536128 |
| Final production/unit/integration build | 32004395008 → 32125300736 | 270559895552 → 270559047680 | 252875931648 → 252401864704 |
| Initial matrix (2214 empty success, mobile compiler refusal; scratch 0) | 32160497664 → 32160546816 | 270559047680 → 270559047680 | 252401885184 → 252401885184 |
| Direct 1529 empty, two own-module variants, 1529 mobile refusal | 32162103296 → 32161988608 | 270559227904 → 270559227904 | 252401885184 → 252401885184 |
| Physical policy, self-tests, strict OpenSpec | 31997538304 → 32160710656 | 270559424512 → 270559047680 | 252535922688 → 252401885184 |
| Final integration-only rebuild | 32147660800 → 32147357696 | 270559162368 → 270559227904 | 252401885184 → 252401741824 |
| CFE positive matrix | 32147259392 → 32147251200 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| CFE refusals | 32147251200 → 32147316736 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| CFE/CF source/report units | 32147316736 → 32147320832 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| Common CFE custody regression | 32147320832 → 32147320832 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| First-install units | 32147320832 → 32110276608 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| External units | 32110276608 → 32110276608 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| Legacy CFE compiler | 32110276608 → 32110272512 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| Full drop-in CLI | 32110272512 → 32152907776 | 270559227904 → 270559227904 | 252401741824 → 252401741824 |
| Retained external refs | 32152907776 → 32152686592 | 270559227904 → 270559227904 | 252401741824 → 252401758208 |

The direct probe (62,475 bytes) and separate gate scratch were removed and
verified absent immediately. The final build's one scratch entry was the
concurrent owned gate root, removed after those checks. The CFE import
matrix itself did not create/open a DB; existing first-install/CLI
regressions used their disposable small File fixtures with normal cleanup.
Every final selector left zero scratch entries. No native process, fixture
original mutation or unclassified retained scratch.
