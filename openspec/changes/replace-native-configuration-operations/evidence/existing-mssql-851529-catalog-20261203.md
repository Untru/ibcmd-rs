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

## Native-free exact-build SQL Server proof

The clean `24ad63dc92303be1a1f66e0ac45362da4853c95d` iter binary
(`96c2e3913f3f8af916b16ca7e4eb63587557c9f049a2e7224e1e1ca9e160518b`,
embedded commit verified) executed separate disposable `ru_RU` and `en_US`
SQL Server infobases with explicit `--platform=8.5.1.1529`, empty candidate
`PATH`, and platform executable environment settings removed. The candidate
commands were `infobase create --create-database`, `infobase config import`,
`infobase config apply --dynamic=disable --force`, and
`infobase config export`. The structural apply provided a recovery backup.
After initial apply, two synthetic Catalog application records were inserted
using a separately guarded SQL connection to the disposable test database.

| Stage | `ru_RU`: schema / names and SI / relation | `en_US`: schema / names and SI / relation |
|---|---|---|
| Initial | exact / 17 of 17 / exact | exact / 17 of 17 / exact |
| Existing Catalog Comment | exact / 17 of 17 / exact | exact / 17 of 17 / exact |
| Existing Catalog variable-string attribute | exact / 17 of 17 / exact | exact / 17 of 17 / exact |
| No-op repeat | exact / 17 of 17 / exact | exact / 17 of 17 / exact |

The actual relation column/index catalogs were compared with the frozen
native empty-application-record reference. All existing synthetic application
field values remained unchanged (rowversion may change upon a rebuild), the
two new `_Fld54` field values were both the empty-string native default, and
repeat preserved the complete resulting rows including rowversion. The
initial, Comment, and attribute XML export trees for both locales had no
missing or extra files and exactly one byte-different file, `ConfigDumpInfo.xml`.
Changing the Catalog code length (an unmeasured operation for this exact
profile) was refused, and the complete SQL row/catalog snapshot hashes did
not change. Both disposable databases were dropped after the tests.

Immutable receipt hashes, SHA-256:

- `ru_RU`: `35c3c6c380fe0b6388553121e6ac424f0575e7530490517a0638f65ec4ea8f20`.
- `en_US`: `f5a2f26794b1e5c39a46f5a3aa16bce6ceb8d0b0bca3861216a0f4c847106170`.
- Independent snapshot and tree comparison: `057d9e13fca76453c6d52181af4ecd2cae2920ff247237209870b445f51b68bc`.

This is live evidence for the exact SQL Server existing-Catalog scope. The
File native allocation controls establish the numbering rule separately;
the File and PostgreSQL candidate routes and remaining exact-build structural
transitions have their own open acceptance requirements.
