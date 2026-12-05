# First Constant and FunctionalOption publication

Reviewed component: `459ce1a061c86702689f4bd7ff3c8da73b5dc9fe`.
Independent review: APPROVE; all three findings from the first review are
closed. The evidence describes first publication of measured public sources,
not full configuration or release acceptance.

## Native semantics

- Allocate adjacent Const and value Fld numbers; publish a singleton
  relation with the native one-byte RecordKey (`0x31`), clustered ByKey
  index and typed empty value components.
- Derive registry flags, NamesTables, all three generated TypeIndex pairs,
  TypeSets, presentation properties and ConstantValueManager/ValueKey XDTO
  from the closed staged metadata. DefinedType aliases lower to their
  native actual value types and create direct, inverse and global HelpProps
  type-use properties, without inventing a definition or a runtime value.
- Both native versions accept prefixed XDTO names with leading digit/dash
  or dots, and reject names containing whitespace or a hash that make the
  complete XDTO type name invalid. Native also rejects nested DefinedType
  definitions. Reproduce the actual admissible domain.
- FunctionalOption content remains in the complete descriptor. Its inverse
  service cache includes only measured eligible registry classes; the
  visible targets are inserted in actual registry order and serialized
  through existing native UUID hash iteration, not XML Content order.
  Membership lists preserve the declared option order. The two full
  native Coverage controls and two owned-member detail controls observe
  72 distinct classes (37 eligible, 35 excluded), with no profile conflict.
  Twenty-three prefix controls, ten 24-target controls including reverse
  order/collisions, and two 12-option overlap controls establish the
  ordering, including hash growth.
- Composed Node/distributed register, Enum, Constant and ScheduledJob
  allocations and schema/type-index traversal are independently measured
  rather than assuming allocation order equals schema order.

## Final reviewed evidence

| Check | Exact results |
| --- | ---: |
| Independent native File stages and own plans | 73 / 73 |
| Complete SI row comparisons | 1,168 / 1,168 |
| Constant singleton seed groups | 393 |
| Seed cell comparisons | 808 / 808 |
| Actual own File apply, no-stage repeat and original backup | 73 / 73 |
| Newly created relation row comparisons (including empty and composed relations) | 738 / 738 |
| Native XML readback of final own and native copies (12 cases) | 402 / 402 files |
| Live SQL apply/rehearse/repeat/drift refusal/exact recovery | 12 / 12 |
| Affected xtask check | 7 / 7 |

The candidate File and SQL tests were launched without a platform PATH.
Native was used only to establish or read back independent controls.
PostgreSQL stages were imported by the native oracle. SQL Server used an
exact public native File ConfigSave fixture staged in a disposable own
database; this does not claim end-to-end SQL Server XML import parity.
Both backends on 8.3.27.2214 and 8.5.1.1529 verified scalar defaults,
references/composites and DefinedType-backed Boolean options; all twelve
databases were verified dropped. Recovery refuses an altered singleton
RecordKey and succeeds after restoring the exact cell. No dependency,
application-specific rule or existing policy-baseline allowance was added.
The scoped policy change has three zero-occurrence production records and
two measured XDTO writer XML-policy occurrences.

| Immutable evidence | SHA-256 |
| --- | --- |
| Aggregate final component manifest, 29 cohorts, 12 SQL manifests, 2 exports, gate receipts | `965b3655c72da780ac1a4c78519f17733aa97788e3907e95f358a01ed18ee203` |
| Final read-only replay executable | `da8ccdb96c89c935e1261041a39f3cc6296703b000346fe5c883c4c75d37ce42` |
| Final own File apply executable | `acd5bc508b09ebdeae4117f06f6b44b07b2a5c921d6b3e9cd121d76a741ac00d` |
| Final 27 native XML readback | `c90c26cca5f666184c3e97b872f73376fb7c9ea1c7a84fc3e3747d731efdfa7a` |
| Final 85 native XML readback | `c650c8dbe0fa8891f8be6f304143f29951913affc33163f98b3c2b39d7592466` |
| First independent review (REQUEST_CHANGES) | `5aeaed5094258ddf8339df6f9b61cf5846760174f2fca16c72ae01c7c930b244` |
| Final independent review (APPROVE) | `fff2a8b298d450741b203c38b142a2952446c07cfa1fb1f7d30f80ce0e2d629c` |

The aggregate manifest and public laboratory artifacts are retained
outside this repository. The reviewer independently reproduced every
final replay report byte for byte. The complete combined Coverage
configuration was used independently to measure visibility classes and
hash order, not admitted to the own first-publication plan.

## Remaining contract

The new initial Boolean-store route covers measured ordinary Constant
stores, including declared Boolean types. Register-backed functional
options require the InformationRegister physical and service model.
Constant forms, actual data-history effects, other families, existing
generation updates/dynamic adoption and whole-configuration backend/source
matrix require their own acceptance evidence. No native fallback is used.
