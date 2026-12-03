# Initial Bot incoming queues — 2026-12-03

Component `315112f9645817fe28c5259bdb91cd440a21a47c` (the behavioral
implementation is `fde6edf20471af4511b0bf55d224c10b35ebf01d`).

The independent public Coverage Bot descriptors (both predefined values)
were first imported and applied in separate disposable native File bases.
The mixed controls also exercise pictures, localized synonyms, reference
owners and members, enumerations, a distributed exchange plan and constants.
Each Bot gets an empty `EcsBotInQueue` relation, after Catalog/Document
member allocations and before ExchangePlan member allocations. Native
DBSchema writes these relations before Node/distributed/enum/constant
relations. Both unique keys depend on RecipientCode. The system Bots
table remains empty regardless of the predefined flag.

The implementation uses the closed metadata reconstruction gate and the
shared physical schema lowering. It does not construct a runtime Bot
instance, invent any queue message, or depend on a native executable.
The first regression failed on both profiles with
`first-application schema/service generation for Bot is not implemented`.
The corrected scope-specific regression accepts the two declarations
and asserts queue columns, indexes, no seeds and unchanged unrelated SI.

| Measurement | Result |
| --- | ---: |
| Independent native controls and own planned publication | 6 / 6 |
| Exact SI payloads | 96 / 96 |
| Actual File apply, exact promoted configuration, no-stage repeat and backup | 6 / 6 |
| Actual created relation row comparisons | 48 / 48 |
| Bot queue definitions, including field types, nullability and index components | 12 / 12 |
| Native readback XML files on independent published copies | 206 / 206 |
| Live PostgreSQL and MSSQL rehearse/apply/repeat/guarded exact recovery | 4 / 4 |

All four SQL cases are composed controls on 8.3.27.2214 and 8.5.1.1529,
with two empty Bot queues and two unique indexes per queue. PostgreSQL
used native-staged XML for the oracle; MSSQL used a verified synthetic
File ConfigSave stage in a disposable own-created database, not an
end-to-end XML importer acceptance claim. The own apply calls were run
with no native PATH. All four databases were verified dropped.

| Evidence | SHA-256 |
| --- | --- |
| Replay binary | `360d9aa7a03079b71e5bf5ef4d04bd19d6e4c68c171c5bb9bd260219bf6940c3` |
| Own File apply binary | `099cffd2c5617d3bb7099e2bc65231a7dcc3e8cff165d30c09bff762149f202e` |
| Readback manifest | `45cb0101eb4d14849be5d1a87a9edabf75a877e5b86425f65da6665adb0ed1f4` |
| PG 27 | `932bf8724b08b54e4016223e8767cdd63e318dcf19c1bb31ee714f54a716b4c8` |
| PG 85 | `cc64f24854179c5b76afbaef8815ae53b6cb14bcc9cd4a244a3bfa10d7f7b47b` |
| MSSQL 27 | `5c21d11398b7a1f4823b1cc2c1019e65df92dad0515775388c01aca81bc74294` |
| MSSQL 85 | `d1dcc61e7fba1b22623cf96d0e9cc9ce477f9bc5c3b8da0cdb927b207d04df51` |

Independent review found one physical-adapter policy fingerprint change,
fixed by separating Bot's physical capability from the existing
descriptor-only match. The policy guard passed without baseline changes,
and the reviewer returned APPROVE after independently rerunning all six
replays (byte-identical reports), checking the physical definitions and
XML file SHA pairs, inspecting the four SQL receipts and running the
120-test bootstrap binary. The exact published candidate retains the
same admission truth set as the first measured component.

This is a first-publication checkpoint only. Four read-only combined
Coverage preflights, both platform profiles and both original/Russian
locales, now proceed beyond Bot and refuse the unrepresented ordinary
CommonForm route. A full matrix of configuration import, apply, update,
extension and recovery routes is still required for #817.
