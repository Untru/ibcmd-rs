# Actual compact mixed first publication on PostgreSQL and MSSQL

2026-12-06. The authored clean-room source combines the ordinary Catalog,
Document, CommonModule and scalar resource fixture with the 11 generated
Constant domains (Boolean alias, text, decimal, date, fixed/unbounded
string, UUID, storage, single/multiple/composite reference), two
FunctionalOptions, DefinedTypes, Enumeration, 22 InformationRegisters
(plain, periodic, totals, recorders, typed resources and display cohorts),
and a recorder Document. It uses the same pinned public fixture identities
as the compiler/first-publication tests (`e059932b…`). No typical application
source, native executable, Designer or EDT was used.

| Actual backend | Exact build | Separate XML → apply → export | Active CF → new create --load --apply | New create --import --apply | Physical census |
| --- | --- | --- | --- | --- | --- |
| PostgreSQL 18.1 | 8.3.27.2214 | PASS | PASS | PASS | 50/50 |
| PostgreSQL 18.1 | 8.5.1.1529 | PASS | PASS | PASS on isolated retry | 50/50 |
| SQL Server 17.0.1155.3 | 8.3.27.2214 | PASS | PASS | PASS | 50/50 |
| SQL Server 17.0.1155.3 | 8.5.1.1529 | PASS | PASS | PASS | 50/50 |

Every successful cell compared all 55 source files byte-for-byte between
staged, active, CF-created and combined-XML-created exports, excluding only
the ConfigDumpInfo generation; `export info --out` equaled the full export's
inventory exactly. Text/binary/empty binary contents equaled the authored
payloads, and selected `export objects` returned the exact text. All held
first-publication SQL receipts completed; Config 57, ConfigSave 0, Params 23.
Every physical census on XML and CF targets matched the same 50 application
relation names, row counts and complete ordered column/type/nullability
fingerprints, including 11 Constant singleton tables with one row each and
35 register-family relations. Typed values/indices are covered independently
by the portable/SQL receipt and File tests. Generation-id, check, info/status,
selected objects and no-stage repeat completed. No user database was used.

PostgreSQL candidate code `84ad6eee2` / evidence-only `b44d5569e`, binary
SHA-256 `80538392c2aab644ab2a6fb6e32260eb0c56782bc63f87d8e5323adf988ef176`.
SQL Server candidate `fbb8a2d4c` adds only the separate #904 bulk-stage
collation fix to this same code tree, binary SHA-256
`3af8c1aa6bad9b2c3775c656e29675333efa9a8def2286664aa99f00084b2577`.
The subsequent #897 custody/report corrections do not change the main
first-publication planner. The candidate PATH was empty, and SQL Server
localhost-only certificate trust opt-in was explicitly authorized; no
server or Windows trust/configuration change was made.

The first PG 1529 mixed combined create returned SQLSTATE 55P03
`could not obtain lock on relation pg_catalog.pg_class` after successful
creation/staging. It reported failure, not application success; the separate
XML/CF and physical census in that cycle had already passed. The next
isolated retry with combined create first completed the full cell without
bypassing any lock or changing PostgreSQL settings.

Cleanup: 15/15 unique databases (12 successful and 3 transient-refusal
cycle targets) dropped and verified absent; all 12 MSSQL MDF/LDF files
absent. Five F scratch roots removed/checked absent, respectively
155,132,406, 150,317,424, 155,149,272, 154,493,204 and 154,510,076 bytes
including the sealed candidate copy (no heavy result retained). MSSQL D
free returned to 33,263,304,704 bytes after each MSSQL cycle. The concurrent
agents' F/C build usage is accounted separately. This is actual initial
mixed-cohort acceptance, not every metadata family, active extension
operation, retained structural change or native parity comparison.
