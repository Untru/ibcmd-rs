# Live SQL accumulation registers and command metadata — #900, #901

Integrated source `64f9668f7e22b19ab5469d95154481e01efe9533`, tree
`03d9b77a9964734d602c8642094fb8ceb69c5c47`, candidate SHA-256
`af8f8125261e4c40fa987df190fedfcca502950951b225420e9c0b6e96605f41`.
PostgreSQL 18.1 and SQL Server 17.0.1155.3, both exact profiles, direct own
client with empty candidate PATH and isolated settings. No native tools.

Compact generated source derived from the pinned public fixture recipes:
five accumulation-register variants (Balance, Turnovers, standard-command
and help flags, split totals with two dimensions/two resources/attribute),
one recorder with ordered links; three CommandGroups, three CommonCommands
including named and opaque references, explicit picture/shortcut/parameter
properties, and a native-byte authored BSL command module. Ordinary C/D,
module and scalar resource control remains in the same source. No typical
configuration copied.

| Backend | Profile | Separate XML, CF create, combined XML | Exact files | App tables | Accumulation | Option relations |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| PostgreSQL | 8.3.27.2214 | PASS all three | 28 | 23 | 20 | 5 |
| PostgreSQL | 8.5.1.1529 | PASS all three | 28 | 23 | 20 | 5 |
| MSSQL | 8.3.27.2214 | PASS all three | 28 | 23 | 20 | 5 |
| MSSQL | 8.5.1.1529 | PASS all three | 28 | 23 | 20 | 5 |

Config/ConfigSave/Params=30/0/23. Every staged vs active, XML vs active CF
and combined XML export matched exact file hashes (only ConfigDumpInfo
generation excluded); export info matched the active inventory exactly.
Status, selected objects, check, repeat apply and generation remained
correct; the authored command-module bytes matched exactly. All three
databases per cell have identical names, ordered SQL-native column types,
length/precision/scale/nullability and row counts. The single split seed
was checked independently in every database: little-endian _RegID
`FB87B2661A0DB350950EBECABE900A40`, period/actual/periodicity/repetition/
useTotals/minPeriod/splitter/minCalculatedPeriod on PG
`0001-01-01|1|9|1|0|3999-11-01|1|0001-01-01` and on MSSQL
`2001-01-01|1|9|1|0|5999-11-01|1|2001-01-01` (offset 2000).
This is own first-publication acceptance, not a subsequent structural
change or native byte-parity claim.

Cleanup: all twelve disposable SQL databases, twelve SQL Server MDF/LDF
files and four scratch roots (155,163,015; 155,172,191; 154,437,511;
154,446,617 bytes) verified absent after each cycle. Two earlier PG harness
attempts exposed test-construction defects (signed PowerShell UUID literal,
wrong reference-vs-GUID byte order in the independent assertion); they
created respectively one and three disposable databases. Both scratch roots
(134,436,476 and 155,163,063 bytes) and all four databases were verified
absent before the corrected runs. No product changes were needed for those
test defects. Free bytes per corrected cycle (other builds concurrent):

| Cell | C before / after | D before / after | E before / after | F before / after |
| --- | --- | --- | --- | --- |
| PG 27 | 27744006144 / 27667234816 | 33262780416 / 33212448768 | 270518386688 / 270533287936 | 241515900928 / 241361031168 |
| PG 85 | 27667234816 / 27500457984 | 33212448768 / 33212448768 | 270533287936 / 270574686208 | 241361031168 / 241365381120 |
| MSSQL 27 | 27744006144 / 27504672768 | 33262780416 / 33262780416 | 270518386688 / 270522597376 | 241515900928 / 241381384192 |
| MSSQL 85 | 27504672768 / 27477299200 | 33262780416 / 33262780416 | 270522482688 / 270574686208 | 241381384192 / 241507487744 |
