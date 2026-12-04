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
