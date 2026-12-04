# MSSQL metadata generation controls on 8.3.27.2342

The controls used БСП 3.1.11.309 (XML 2.20) on SQL Server 17.0.1155.3.
Each side started from a disposable copy of the same native baseline. Both
thin clients and the server worker held HASP licenses according to the
cluster inventory.

The native route used `ibcmd infobase config import files --partial`.
The candidate route used `ibcmd-rs infobase config import` for the template
and catalog-form cases. The native tool staged the same source on each side
for the 509-row boundary. Both routes used
`infobase config apply --force --dynamic=force --session-terminate=disable`
while the first client remained connected. The probe checked the session
number and sampled the result again after the second client connected.

| Case | Native stage | Candidate stage | Native apply | Candidate apply |
|---|---:|---:|---:|---:|
| Text, spreadsheet and HTML templates | 9 rows | 6 rows | 7,497 ms | 7,121 ms |
| Existing managed catalog form | 5 rows | 4 rows | 7,719 ms | 6,947 ms |
| Managed forms of all 16 typed owner classes | 16 changed form bodies | 20 rows | 17,604 ms | 8,935 ms |
| 253 existing common module bodies | 509 rows | 509 rows | 18,930 ms | 32,353 ms |

The same old session saw the original value and the new session saw the
updated value in each case on both sides. The catalog case opened the
actual list form and observed its visible title. The baseline CLI at
`c737859d` refused the form on its owner classification and refused the
large stage at the old 128-row limit, leaving both stages intact.

The 16-owner case opened one managed form per supported owner class and
checked every visible title in each client. The old session continuously
reported all 16 original titles. The new session opened all 16 new titles.
The fixture has explicit form modules. Native partial import preserves an
existing module when the source file is omitted, which would otherwise
couple a simplified test layout to the original form code.

The large stage had 253 changed module bodies, 253 unchanged descriptors,
and three service rows. After apply both sides had empty `ConfigSave` and
253 corresponding body aliases. The `info` and `text` elements matched
byte-for-byte in every body. Full raw streams differ. The inflated V8
containers match after masking the element creation and modification times
and unused block padding. Dates differ in all 253 pairs. Seven pairs also
differ in padding.

Candidate binaries (SHA-256):

- `c737859d` for the three templates.
  `87ceb1d22a5ec6382d121ef33f2b46737492b78e6c7f7e01d30caefea6a1eec7`
- Code of `a895d3c4c` for the catalog form.
  `0b11fb408ca9e77c390f7eabf77c87ef5dec84374acbaa072ebef842ce5ee51d`
- Code of `2b7d1a723` for the 509-row stage.
  `d6e7d55a19a0c3d07a9d17048fe3f1e63da6d8e7814853ea53c3d34c62762ca3`
- All 16 typed owner classes.
  `c0dcfa33e7fd3cfb220a20d953d4a75ffcceab7ae91e0645b336328951168118`

The row-limit unit tests exercise both 509 and 510 rows in all four planner
modes. This page's runtime observations cover online activation.
