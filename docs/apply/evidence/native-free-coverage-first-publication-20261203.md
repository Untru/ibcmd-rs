# Native-free combined Coverage first publication (#817)

Measurement date: 2026-12-03. Exact fixture pin `5c77` (see the candidate's
submodule tree); sealed candidate `e7416a697c894d479676d1cd259dd7081f004a57`,
`cargo build --locked --profile iter`, `build-info` reports `dirty: false`.
Executable SHA-256:
`786bd149dd6351df62ae8c2c874785d486272434f97eff0be258e91703bb08c0`.

All twelve actual CLI cycles created an absent disposable database, imported
XML or loaded CF, applied, exported, then repeated apply and export, with the
candidate's PATH empty and platform variables removed. Native tools were
used only to construct the independent oracle. The fixture is the generated
combined Coverage, not a typical application's proprietary configuration.

| Profile | Backend | CF source files byte equal | XML source files byte equal | DBSchema | SI and DBNames |
|---|---|---:|---:|---|---:|
| 8.3.27.2214 | File | 2626/2626 | 2626/2626 | equal | 17/17 |
| 8.3.27.2214 | PostgreSQL | 2626/2626 | 2626/2626 | equal | 17/17 |
| 8.3.27.2214 | SQL Server | 2626/2626 | 2626/2626 | equal | 17/17 |
| 8.5.1.1529 | File | 4410/4410 | 4410/4410 | equal | 17/17 |
| 8.5.1.1529 | PostgreSQL | 4410/4410 | 4410/4410 | equal | 17/17 |
| 8.5.1.1529 | SQL Server | 4410/4410 | 4410/4410 | equal | 17/17 |

No source file missing or changed; the sole additional file relative to the
input source is the generated `ConfigDumpInfo.xml`. Repeat state and export
are identical (2627/2627 and 4411/4411 files, including that manifest).
CONFIG logical row inventories match the native File oracle completely;
all CF-route logical rows except `versions` match byte-for-byte. XML-route
logical comparison with the CF oracle records 1104/1940 differing physical
payloads, despite identical exported source, and must not be presented as
raw XML-import parity. All disposable SQL databases were dropped.

Sealed run index SHA-256:
`1e1e8ea80eae05ba8f9348b87bb4d9b579fd456f41dce4e9e54b200bfccb9532`.
The twelve manifest hashes were independently checked against the index.

Separately, actual native PostgreSQL and SQL Server reference databases were
created, staged, applied, exported and checked against the candidate CF
routes on each exact platform. Both backends' actual table and column
inventories match: 413 tables/2736 columns/1148 indexes on 27 and 430
tables/2854 columns/1195 indexes on 1529. PostgreSQL index definitions match;
SQL Server index structures match except the measured first-publication
clustered primary-key page-lock option and core table lock-escalation
options. Generated SQL Server index names include volatile generation and
random suffixes. Native direct export comparison is 2626/2627 and
4410/4411 byte-matched; the sole mismatching file is `ConfigDumpInfo.xml`:
two native unversioned entries omit `configVersion`, whereas this sealed
candidate emits the nil UUID in each. The native `Files`, `Params` and
host bookkeeping row inventories also require separate classification.
The actual SQL comparison manifest SHA-256:
`81cfb4308d33ec022d9b5e9ed03005379c20dfb3b723c4874671472d0a478d6f`.
The raw discrepancy classifier SHA-256:
`b8d0b1e641e2d425278be617971a30611217eacf6e35fdbfdb7259d5e8525d74`.

This is first-publication evidence, not a claim of universal apply, EDT,
dynamic-update, extension or existing-state migration parity. Remaining
differences and mandatory checks are not waived.
