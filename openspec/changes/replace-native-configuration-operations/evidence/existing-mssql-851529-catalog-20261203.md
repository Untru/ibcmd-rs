# Exact 8.5.1.1529 existing Catalog allocation (2026-12-03)

Issue #817. This is a deliberately separate capability from initial or full
exclusive publication. Independent disposable native File and MSSQL controls
show a release-specific DBNames transition. SQL Server 8.5.1.1529's initial
one-Catalog state had `Reference53`, a reservation at 54, and `Consts55`;
the existing Catalog comment changed neither schema nor names. Adding an own
variable-string attribute assigned `Fld54` and retained header 55, whereas
the old append-only planner assigned 56. Native and own application XML were
equal; the prior own run used the explicitly diagnostic 1150 release alias,
which is **not** 1529 acceptance.

Two-catalog File controls, same clean-room source shape:

| Exact native build / initial state | First new B field | Second new B field | First new A field | Later new B field, historical entry still present | After native cleans historical ledger |
|---|---:|---:|---:|---:|---:|
| 8.3.27.2214, initially no own fields, max57 | 58 | 59 | 60 | 61 | not measured |
| 8.5.1.1529, initially no own fields, max57 | 55 | 56 | 58 | 59 (removes historical Fld55 after allocation) | 55, max59 |
| 8.5.1.1529, initially one own field per Catalog, max59 | 57 | 58 | 60 | 61 (removes historical Fld57 after allocation) | 57, max61 |

The reservations are global, not one per owner's first field: both first
two additions were to the **same** Catalog. A mature initial state may
reuse them. The removal apply retains the field's ledger entry; the next
native apply allocates another number and then cleans the old name, making
that hole available only to a subsequent apply. The independently measured
8.5.1.1150 mature first publication instead keeps its reservations unused
while appending later names, like 8.3.27.2214. None of these observations
justifies using the exact profile's rule as a release alias.

Native receipts, SHA-256 (full raw state and actual command logs retained
in the maintainer's lab, not in source control):

- MSSQL exact 1529, comment and attribute: `9d8813238d65e979acb1f696e5ef4d61e0e947b0aeaaba9a255c0a4f0c9a9472`.
- File 1529, virgin: `5d34cf7c821969ec0b584e13fe216222f858c814375a8b0d9166c1d2bff5b9c1`.
- File 2214, virgin: `5ec3266370bbec8a52b59a1f302828a6a9b852ec25000beaadede564dbcf29d6`.
- File 1529, mature: `d62db05b00302c721cd08e45c8341c8fffa22546167f36b3ba8abf2c5826826c`.
- File 1529, historical follow-up: `be87dd7f7f859aa64929f6bc4260e7cd3642b0436e6ce1e513670365bc55cb16`.
- Prior frozen 27/1150 mature comparison: `c65d63c37d2c39d5d2f7a7a17f8e94dd94c339d7dde01a9bb5054dc01692358d`.

The generated regression's RED case returns 58 rather than native 55
(`62fb01b989abe1b0cf629795088b708331b35c7cf60cac81b78606b95fa303ea`).
Exact numbering requires a conflict-free DBNames ledger, a dense system
prefix, no unknown terminal reservation and complete physical field
correspondence. It never removes an existing entry to create free space.
The exact 1529 historical cleanup transition and other structural families
remain outside this narrow proof; a stale ledger cannot be published by
the exact planner until its cleanup has been modelled. Other platform
allocators retain their existing monotonic contract.
