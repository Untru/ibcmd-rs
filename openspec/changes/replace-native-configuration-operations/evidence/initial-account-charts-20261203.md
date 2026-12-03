# Initial ChartOfAccounts publication

The generated Coverage first-publication snapshots on 8.3.27.2214 and
8.5.1.1529, in each locale, contain 16 account charts with no own fields or
extra dimensions (`MaxExtDimensionCount=0`). They vary code/description
length, code series, order length, flags and presentations. Every native
chart descriptor is preserved from ConfigSave to Config. The existing
AccOpt singleton has no new rows.

Native DBNames allocates the Acc main relations after ExchangePlan Node and
before catalog/document main relations. Their reference table uses ID,
Version, Marked, PredefinedID, ParentID, Code, Description, optional
OrderField, Kind and OffBalance, followed by the previously allocated
common field. All indexes, reference kinds, qualifiers and relation tails
are generated. A chart-first unallocated common field, zero code or
description length, extra dimensions, child bodies, history and unknown
descriptors are refused before publication. Existing active descriptors
are not rewritten.

Native generated TypeId/ValueId pairs are independently identified by
category, in Object, Ref, Selection, List, Manager, ExtDimensionTypes,
ExtDimensionTypesRow order, indices 0–6. The ordinary chart Ref/Object and
all-reference sets apply. HelpProps has optional QuickChoice then the Ref
type, and the chart presentations enter their native sections. The XDTO
object uses the enterprise AccountType namespace and optional Order field.

Four public native controls give identical normalized complete schema and
exact XDTO chart-block digests (only dynamic table and common-field
identities are normalized in the schema):

- schema `a03606e103846bf3ffe46153dfc887c5b6a795b83ff0d524b09f37627e4eb32f`;
- XDTO `6295fbd1be4b77c07bfb28f3d4723850eb172f7a1f61426f12e7b73d0c13b1df`.

Permanent tests on both profiles first refused all four plain/composed
controls on `57e6d4dc8db74f8dbd3b4fd184f937671c40c3bb`. They now compare
the complete native relation definitions, exact XDTO blocks, all seven named
type pairs, typed help/sets, allocation phase and refusal boundaries.
`cargo test --locked -p ibcmd-restructure-engine --test bootstrap` passed
152/152, including byte-identical mandatory/optional ValueStorage and UUID
properties and the existing characteristic-chart native XDTO digest.

The physical-adapter inventory adds only an empty account-chart file scope
and replaces one generic XML formatter fingerprint, count one, because
the same former core formatter accepts the schema-selected namespace for
AccountType. Old `434646888d70ca4e9b2274abc4f38f9dc072d80c5ded7c41a2fb57ce0238a5e4`,
new `6ed81816c20ccd5dab6922a19a67583198e8521370ad46ebc69bd3c997880b77`.
No unrelated inventory entry or allowance changed; semantic review of the
exact delta is required before integration.

Read-only full stage preflight on all four frozen configurations passes
the account-chart gate and stops at the still-unimplemented AccountingRegister
family. Executable SHA-256
`32893af421fad7022e99cbd5403b247e9cb7157bf8ce5663784f2957480cafa6`, exact Cargo
JSON artifact mapping. Report `coverage-first-apply-preflight-account-chart.json`
SHA-256 `bcd3328f185b6d2eed1b0580d97b8724a40f31cac992467783f651d91434b369`.
All four before/after database hashes match. No new native execution took
place, and this is not full Coverage publication or complete chart lifecycle
acceptance. Live File/SQL backend proof and further valid chart layouts
remain open.
