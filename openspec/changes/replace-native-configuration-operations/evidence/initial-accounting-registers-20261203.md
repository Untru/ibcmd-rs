# Initial accounting registers — measured family

Scope: first publication on an empty, platform-profiled database, of the
public generated Coverage accounting-register graphs. The chart has zero
extra dimensions; each register has one numeric balance resource and one
known recorder. Correspondence and totals splitting are measured separately.
An unsupported combination, unrepresented child or non-balance resource,
unresolved recorder/chart, newly allocated shared field, or incompatible
physical/type/XDTO contract refuses before publication. This is not a claim
of arbitrary register evolution or successful live File/SQL mutation.

## Native evidence

The existing four immutable generated Coverage stages/postimages (English and
Russian, 8.3.27.2214 and 8.5.1.1529) contain 6/7 owners respectively. Measurement
inventory `accounting-calculation-families-frozen-v3-20261203.json` has SHA-256
`5f64a6b01ae69c83ee35fbb92273a369184da582c1d5ff9d8579e7214847f354`.
The separate normalized accounting/calculation companion inventory has SHA-256
`390a7b827989ae844caa46ad7a13561a4ad92efedf2fa02cf7ffc6c15568c105`.
These research artefacts remain in the lab, not committed binary fixtures.
The permanent suite sources only the pinned public generated fixture tree.

Each movement allocates `AccRg`, its `Fld`, `AccRgAT0`, `TurnoverDt`,
`TurnoverCt`, `Turnover`, optional `AccRgCT`, then the options relations are
allocated in a second pass. Movement records bind the actual chart and actual
recorder. The movement indexes preserve clustered period, record-number
recorder and account/debit/credit keys. All four widened balances remain
nullable even with totals splitting; optional correspondence relations and
their debit/credit/period indexes have their measured shapes. Ordinary option
tables start empty; splitting uses the typed native initial row with the
owner's little-endian GUID and minimum period. The registry class/member IDs,
recorder-owner map, six generated `TypeIndex` category/ID pairs (descriptor
also has an ExtDimensions pair), RecordSet type membership, and 5/6
`NamesTables` entries (English/Russian names, flags, nil main type) derive
from the measured contract. XDTO emits Record, RecordSet, RecordKey and
ExtDimensions with the actual recorder/chart reference types and common
attribute properties. Localized cache text is rebuilt with native newline
normalization and tested against the stored descriptor.

The normalized entire accounting `DBSchema` fragment (only allocated table
numbers and referenced table names replaced by role labels) and concatenated
literal XDTO blocks match the native controls:

| Profile | Relations | Normalized DBSchema SHA-256 | XDTO blocks | Raw XDTO SHA-256 |
|---|---:|---|---:|---|
| 8.3.27 | 19 | `caefe7759fd96015ca06a8467027d3efeeba427b62c22cf312799e77b08f233d` | 24 | `e3b11e98bbc8de7a62b459ecd93864977dd09e7269bd7af064ec3c1ac43d0d6d` |
| 8.5.1 | 22 | `8e49307e2fd1cf824af1f113674e3765f5fb454d0cc58e7e09ecce648c232bff` | 28 | `7039cf33b72be043bfcd55088ea67e8ad6f8155a9ae375936b4bd81b87c78c10` |

Numeric FieldEntry references are separately asserted against exact allocated
chart/recorder IDs so normalization cannot hide a wrong business reference.
Cache tests independently assert each generated `TypeId`, `ValueId`, category
slot, registry class, native virtual name/flag and recorder owner.

## Verification

* Before implementation, the permanent full-control test refused both
  profiles with `first-application schema/service generation for
  AccountingRegister is not implemented` on `db4d3fc41`.
* `cargo test --locked -p ibcmd-restructure-engine --test bootstrap accounting_registers:: -- --nocapture`: 3 passed, including measured schemas/caches/XDTO, ordinary+multiline cache text with both literal LF and CR/LF character references, missing recorder/non-balance refusals and unchanged existing tabular/composite XDTO property bytes.
* `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`: 155/155 passed.
* `cargo fmt --all --check` and `tools/validate-physical-adapter-policy.ps1` passed.
* Read-only four full generated Coverage preflights: all progressed from
  AccountingRegister refusal to the next unimplemented ChartOfCalculationTypes
  family in this standalone candidate. Input stage hashes remained unchanged.
  Receipt `coverage-first-apply-preflight-accounting-registers.json` SHA-256
  `d722e8b8929daca2634cf4b22f7255c054c8913502970effc8538f1a30a832e4`;
  exact Cargo JSON-linked diagnostic SHA-256
  `0b90c71c26e81363518bc447fc43cf51d66f46ebd9c34e47c5b7499c5f3a557b`.

The guarded adapter inventory adds one empty scope for the new typed
accounting module and replaces, not adds, two generic XDTO renderer
fingerprints, each count one, as approved for this candidate's review:

* Repeated reference: `f46b2692aac75a62a11e8d739db87d566bf02ac913da1abb1e41c240107a9bd9`
  → `009da6b595043f1301485ddf79913275fb5d610107148d00ecf9920bdb1d7984`.
* Untyped nillable property: `770418b41a2a4a2208296541a479e3963d206b74befaa8dc35ea4f7fc997f2b9`
  → `994811ca6f776316fee5bf0db16b9db9ad7d6abf6480a0358641e33696558e9a`.

No new literal-routing occurrences, unrelated policy allowance, private raw
fixtures or platform subprocess fallbacks are introduced. The prior tabular
and composite property bytes are explicitly checked. The final integrated
branch must retain a single common renderer, re-run all integration gates
and separately demonstrate real File, MSSQL and PostgreSQL application.
