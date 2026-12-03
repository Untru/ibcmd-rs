# Initial bodyless CommonForm declarations — 2026-12-03

Reviewed component `0dd60bebdfff396d6c5e22140d6099b775708e30`.
The public combined Coverage source contains valid native Ordinary and
Managed CommonForm declarations with no separate stored body. In the
earlier native combined controls there are six such Ordinary forms in
each profile and five/six bodyless Managed forms, respectively. Native
publication does not invent a body. It still publishes property 15
(form type) and the ordinary registry flags.

The closed descriptor reconstruction now covers CommonForm. Present
managed bundles retain the complete existing body parser requirement.
Absent bodies are retained as absent. The localized ExtendedPresentation
and Explanation properties enter sections 0 and 7 of the presentation
cache. Independent colliding-key native controls compose CommonForm
with FilterCriterion, Catalog, Document and Enum, and separately with
ExchangePlan and Constant. The measured CommonForm presentation phase
follows Constant and precedes Catalog; the shared hash traversal retains
the full native list order.

The new regression first failed with
`initial ordinary CommonForm body/service generation is not implemented`.
Positive and rejection tests cover bodyless declarations, localized
presentations, a malformed extra descriptor field, invalid managed
body and unrepresented present ordinary body.

| Measurement | Exact result |
| --- | ---: |
| Independent native control plans | 6 / 6 |
| SI payloads | 96 / 96 |
| Actual own File apply, no-stage repeat, backup | 6 / 6 |
| Other created relation row comparisons in composed controls | 40 / 40 |
| Native readback XML files on final independent publication copies | 238 / 238 |
| Live PG/MSSQL composed rehearse, apply, repeat and guarded recovery | 4 / 4 |
| Bootstrap test binary | 122 / 122 |
| CommonForm-specific test binary | 24 / 24 |
| Scoped xtask check after the inventory regression correction | 4 / 4 |

The reviewer independently returned APPROVE, reran all six read-only
native comparisons byte-identically, ran the 122-test bootstrap binary,
checked the six actual File reports and passed the architecture policy
guard without new allowances.

The full affected suite exposed its previous assumption that every
managed declaration necessarily has a body. Native first-publication
controls disprove that assumption. The reviewed test-only follow-up
`7c044a4e530258bd1d27e6823df3227096e9bc80` preserves the refusal when
`versions` still lists a missing body and asserts exact sixteen SI
payloads when the inventory consistently omits it. It passed all 24
CommonForm-specific tests and independent re-review; no production
admission change or test suppression was necessary.

SQL controls used native PostgreSQL staging and verified synthetic native
File ConfigSave staging on MSSQL, not end-to-end SQL XML import
acceptance. The own File/SQL apply candidates ran without native PATH.
All four disposable SQL databases were dropped.

| Evidence | SHA-256 |
| --- | --- |
| Native replay binary | `da6dbb084f29550c19a75cbb59c40d2a307b02d30ef1465ff7c7fcafa8afd0f4` |
| Own File binary | `6241d76ce25fc5851feabc36e08614dbe9bdf17d46d43d9145ab7702faebe9e6` |
| Native XML readback manifest | `f773fb788c764d8a39fad456ba8ec42a39a55d6e1d7bdd0bbf5a3794e81076bd` |
| PG 27 | `2c87a3d444d9d5643f3715013a24cf985ac224609476b660db05cb3b032da034` |
| PG 85 | `8b9e000487731dad98e2c9518a3783e7421df009cc1babce1cea4470599b8ea8` |
| MSSQL 27 | `aabf54afb698b3f29e657f2ef6a93c5f0c3826635aba4af20597c6454d0403cc` |
| MSSQL 85 | `a091a3d3fc561b29d7ce76cf970bfca63cdb6cd52bd3bbbf6926a926595ec129` |

Scope is bodyless Ordinary/Managed and already represented managed
bodies. Present ordinary Form.bin and other unrepresented CommonForm
assets (including help) still require independent native evidence and
their own validation. This is not full CommonForm or #817 acceptance.
The four immutable combined Coverage-stage preflights now reach the
unrepresented Sequence schema/service family on both profiles and
both locales, without invoking a native apply fallback.
