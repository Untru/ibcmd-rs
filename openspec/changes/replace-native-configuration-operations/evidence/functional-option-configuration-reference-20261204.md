# FunctionalOption root metadata reference (2026-12-04)

The frozen generated CommonForm composition controls exposed one independent
descriptor mismatch on both exact profiles. The native `CovTemplate_FO.xml`
spells the configuration root in the typed `Content/xr:Object` list using
its declared Configuration name; the previous own export used the internal
index key `Configuration` without the name. The native and own XML line
comparisons had exactly one changed content line in each case:

| Exact profile | Declared root Name | Native readable reference | Old own readable reference |
|---|---|---|---|
| 8.3.27.2214 | Конфигурация | `Configuration.Конфигурация` | `Configuration` |
| 8.5.1.1529 | Configuration | `Configuration.Configuration` | `Configuration` |

These are retained read-only measurements, not new native source I/O. Native
receipt folder `common-form-final-readback-7f188296`, composition controls
`initial-common-form-composition-be7563c5e0` and
`initial-common-form-composition-7daf808c5f`. The exact native FO XML SHA-256
values are `56b70ccdee5778d67414f40f16c505e80547e93c64ed557401c45cc97854daa6`
and `7d3756e281b483a71d7eb40111fee17c5c996df2887409b93c327ef41ed02415`.
Old own receipt `own-existing-common-form-ba14e1b540404651ade887ebaad64af6`
has FO XML digests
`be9cda4d31ef85125b1b1c93cb5628ed24872746ca1ef80cd26cf6bb6069e5ae`
and `f678042a2bb563d8029d7a6e3e1e263754efdda8ffb27bd8555b6e9fb88a25b7`.

The permanent generated tests first reproduced both directions: the model
export printed the bare key instead of the qualified reference, and
compiling the qualified reference refused `unknown metadata object`.
The model now carries the root-only readable alias from the actual root
descriptor or the decoded root row, separate from the existing internal
`Configuration` key. Only typed metadata-reference resolution uses the
alias. It binds the exact declared name and root UUID, rejects an ambiguous
or arbitrary root alias, and does not alter general owner/name lookups or
nonroot references. The exact same native Brace is compiled from the
canonical and historical bare spelling; generated 2.20 and 2.21 tests
verify both directions using the measured Cyrillic and English names.

The old authored generated source itself uses bare `Configuration`. To
keep strict import verification compatible with the measured native
canonicalization, a narrow expected-source rule applies only to the exact
FunctionalOptions descriptor path and direct `Content/xr:Object` text
position. The verifier reads `Configuration.xml` from the same hashed source
census, requires a single declared root name, correct namespace and same
dialect, and rewrites only the legacy bare token. It refuses foreign
namespaces, ordinary attributes, mixed text/elements, duplicate canonical
aliases, wrong descriptor paths or dialects, and unbound/drifting root
inputs. The actual exported XML is never normalized or weakened.

The two model regressions passed after the fix, as did the raw-root name
binding and the complete metadata-model suite (114 tests). The pure XML
regression validates exact byte preservation except the measured token and
the negative contexts; the complete XML suite passed 385 tests with one
existing ignore. The physical-adapter policy guard is unchanged;
the shared reference prefix and metadata kinds are schema-owned constants.
The root `TreeComparer` regression
`functional_option_legacy_root_reference_requires_exact_hashed_configuration_name`
is included for the integrated command gate. No new platform executable
was invoked. The next integrated sealed binary must still demonstrate the
actual CLI own import/export of these generated profiles; the model tests
alone are not a new full-database native parity result.

## Remaining legacy CF read-back and first-apply paths

The exact sealed own-only candidate `c05708d6714bbc826a99cc52fc42188c53a69921`,
SHA-256 `4adf5ac096b5fd4d0136d32d68b79a0cebf69f3efab863a3470e9256d440fff4`,
exported both frozen File compositions with FO XML byte-identical to the
native digests above; the original images were unchanged. It refused an
incorrect root alias without mutation. However the base-aware CF load's
legacy read-back still used a separate index builder that overwrote the
qualified root name with the bare internal key. Immutable own-only receipt
`own-fo-root-reference-0fb424ad8ffb45b49f74786e60f3656b/manifest.json`,
SHA-256 `349658e9e966a104a5f39af428a21a53d87f373bbe47bb016b39c5305e7ea76c`.

An independent compact no-ExchangePlan source with a valid Boolean Constant,
Catalog and FunctionalOption root reference reproduced a second remaining
route: initial own import succeeds, but own apply refused `unbound functional
option metadata target` in the bootstrap cache planner, on both profiles.
Immutable own-only receipt `own-fo-minimal-file-9b8016ec668b455d99782cf9e61cc25a/manifest.json`,
SHA-256 `ff83a3e2d7c40b2bf944ca4af4e4562fefaa2bb0c0e2f19a2e0878a38abcb141`.
The exact legacy dump unit regression also failed: only `Configuration`
was returned rather than `Configuration.Конфигурация`; unrelated owned
Form/Template reference spelling was already correct.

The remaining CF export index now derives the root alias from the actual
stored Configuration envelope and declared name. The first publication
planner calls the shared typed metadata-reference lookup, so the qualified
root resolves to the same UUID as its historical bare spelling; the root
remains the measured invisible target in the functional option inverse
cache. The CF import read-back normalizes only the expected bare Content
token, and only after both authored/exported `Configuration.xml` resolve
to the same root UUID, declared name and XML dialect. It does not normalize
the actual export or admit another root identity.

- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap functional_option_initial_content_is_bound_to_registered_metadata --no-default-features`:
  pass on both profile branches, with new qualified root + Catalog Content
  check and exact cache count (only Catalog visible).
- `cargo test --locked -p ibcmd-dump --lib functional_option_refs_use_canonical_configuration_and_owned_resource_names --no-default-features`:
  pass on the generated 2.20 Cyrillic- and 2.21 English-named roots, preserving
  unrelated resource names.
- The permanent root load test
  `filesystem_fo_verification_binds_the_same_declared_root_identity` checks
  no alias drift, unrelated path, changed output and changed root UUID/name.
- Physical-adapter policy passed with unchanged baseline.

The corrected compact actual File legacy/canonical/inverse controls still
need the corresponding sealed integrated candidate. No native source I/O
occurred in these follow-up tests.

## Actual own-only compact File alias acceptance

Exact sealed integrated `f17401c88307f842c4f98546b5b73f85409b4fec`, SHA-256
`3ebfa6012313dcb49dd4293c3aa207dd35a421e3bf3a534e044ecb310cf418c0`,
passed 8/8 generated File root-reference cases across both profiles with
`tools/own-functional-option-file.py --alias-only --execute`. The source
has only five generated public XML files: Configuration, Language, Catalog,
Boolean Constant and FunctionalOption. The authored source is 20,334 bytes
on 8.3.27.2214 and 21,300 bytes on 8.5.1.1529; each generated baseline
1Cv8.1CD is 3,629,056 bytes (3.46 MiB). No existing typical application
database is involved.

Both profiles completed own initial creation, bare-reference import, apply
and canonical export; canonical and legacy existing imports, apply/export
and no-stage repeat were exact. A wrong root alias refused without altering
the entire File image. Full physical table definitions, nonservice rows,
registry, DBNames and expected inverse visibility map are preserved, and
ConfigSave drains. The sealed manifest
`own-functional-option-file-c83270239d804076a8ae7d0c721a0649/manifest.json`,
SHA-256 `5e697637c3e4f02a0e8122dd42f7b804977f338f629d07b41b3f6b21330e8cff`,
records `scope=alias-only`, all command/snapshot hashes and
`native_invocations=0`. Retained Content changes use the same runner without
`--alias-only` on the subsequent Content-capable candidate; they are not
included in this alias result.
