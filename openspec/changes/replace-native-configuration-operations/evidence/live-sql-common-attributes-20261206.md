# Live SQL ordinary CommonAttribute publication and descriptor path fix (#907)

Candidate code `af1cfd9c9b25d007dc595e9c58cc7ad8aa201d9a`, own binary
SHA-256 `2ae4e269d9239f1e61c30aec86a7584a95326fbbdbd150d0c5313092eff72be0`.
Local PostgreSQL 18.1 / MSSQL 17.0.1155.3, exact profiles, empty candidate
PATH and isolated settings. No native executable. Public clean-room source
with ordinary C/D, shared automatic and explicitly used indexed attributes,
composite reference/Boolean, and the historically measured valid NCName
`Продажи-Сервис.2026`. The shared index affects the explicit Catalog and
Document only; no data-separation/tenant/security state.

Actual initial PG 27 import on `c4c345221` reproduced a real exporter
defect: the valid dotted CommonAttribute source was emitted under a name
missing `.2026`. Its stored logical name had been split on dots instead of
using the root/owned descriptor graph; the old fallback also replaced the
name's suffix. RED commit `5c4674360` directly failed with `None` for the
known root name. `af1cfd9c9` builds root and child path boundaries from the
authoritative graph and appends XML suffix, including legacy root fallback;
positive raw logical-name test passes both root and owned dotted paths.
The separate legacy composite type-order test-construction issue was fixed
in the authored harness, matching the already measured profile order.

| Backend | Profile | Separate XML, CF create, combined XML | Exact files | Physical C/D relations | Shared indexed owners |
| --- | --- | --- | ---: | ---: | ---: |
| PostgreSQL | 8.3.27.2214 | PASS all three | 19 | 2 | 2 |
| PostgreSQL | 8.5.1.1529 | PASS all three | 19 | 2 | 2 |
| MSSQL | 8.3.27.2214 | PASS all three | 19 | 2 | 2 |
| MSSQL | 8.5.1.1529 | PASS all three | 19 | 2 | 2 |

Every prepared/active, separate/CF/combined tree compared exact bytes,
excluding only ConfigDumpInfo generation. Query inventory reproduced the
actual full dump inventory; status, objects, check and repeat apply passed.
Each database has exactly four shared-attribute source descriptors, including
the full dotted path, exact physical table names, ordered SQL-native column
types and row counts across all input modes. Both C/D relations have the
declared shared fields and indexes. Config/ConfigSave/Params 21/0/23.
The scoped 48 typed portable controls and 12 real File publications are
recorded in the agent's `initial-common-attributes-907-20261206.md`.

Cleanup: all 12 fresh disposable databases, all 12 MSSQL MDF/LDF files and
the four owned scratch directories (155,682,236; 155,689,768; 155,198,914;
155,206,363 bytes) verified absent. PG 27 CF cleanup initially saw one
transient connection; after it naturally exited, the exact owned DB was
dropped normally, verified absent (10,860,223 bytes; E free 270,605,811,712
→270,616,854,528). No forced session termination. Earlier fixture-construction
cycle (no database created, scratch 131,157,499 bytes) and product RED cycle
(one 10,622,655-byte disposable DB and scratch 135,376,474 bytes) were both
cleaned and verified absent immediately.

| Cell | C before / after | D before / after | E before / after | F before / after |
| --- | --- | --- | --- | --- |
| PG 27 | 25354207232 / 25354047488 | 33262780416 / 33262780416 | 270600601600 / 270605975552 | 252643028992 / 252642963456 |
| PG 85 | 25351479296 / 25113141248 | 33262780416 / 33246003200 | 270616784896 / 270632513536 | 252371181568 / 252215762944 |
| MSSQL 27 | 25351479296 / 25113206784 | 33262780416 / 33262780416 | 270616784896 / 270632513536 | 252240027648 / 252371214336 |
| MSSQL 85 | 25113075712 / 25114005504 | 33262780416 / 33262780416 | 270632513536 / 270632513536 | 252371214336 / 252371210240 |

Measured ordinary initial publication only; separation and the unrepresented
owner/index combinations remain explicit open work, not silent restrictions
removed by a bypass.

### Integrated mixed configuration

The same sealed binary completed the combined clean-room case on all four
SQL backend/profile cells. Each used independent disposable databases for
separate XML import/apply, combined XML create and CF create. The 72 source
files agree byte-for-byte excluding the generated ConfigDumpInfo version.
Physical inventories contain 71 application tables (11 constants with
singleton rows, 35 information-register relations and 20 accumulation-register
relations plus five options and the measured owner/common-attribute layout).
The harness also checks exact options seed, owner fields, shared indexes,
ordered table/column inventory, status, generation, check, and repeat apply.

| Backend | Profile | Result | Source files | Application tables |
| --- | --- | --- | ---: | ---: |
| PostgreSQL | 8.3.27.2214 | PASS | 72 | 71 |
| PostgreSQL | 8.5.1.1529 | PASS | 72 | 71 |
| MSSQL | 8.3.27.2214 | PASS | 72 | 71 |
| MSSQL | 8.5.1.1529 | PASS (independent receipt repeat) | 72 | 71 |

Each cycle deleted all three databases, the MSSQL data/log files, and its
scratch tree; checked their absence. The independent receipt repeat for the
last cell also confirmed the preceding run's three database names, six
data/log files and scratch tree are absent. The four preserved receipt
measurements (bytes):

| Cell | Scratch removed | DB sizes removed | C free before / after | D free before / after | E free before / after | F free before / after |
| --- | ---: | --- | --- | --- | --- | --- |
| PG 27 | 157814529 | 13378063 / 13489855 / 13522623 | 25119334400 / 25117024256 | 33262780416 / 33262780416 | 270632120320 / 270665109504 | 252371251200 / 252338872320 |
| PG 85 | 157835813 | 13448895 / 13369871 / 13547199 | 25114607616 / 25111330816 | 33262780416 / 33229225984 | 270665093120 / 270697508864 | 251763965952 / 251465310208 |
| MSSQL 27 | 156653374 | 16777216 each | 25114607616 / 25035948032 | 33262780416 / 33262780416 | 270665093120 / 270697406464 | 251629035520 / 251395293184 |
| MSSQL 85 | 156674642 | 16777216 each | 24875044864 / 24869715968 | 33262780416 / 33262780416 | 270697308160 / 270697205760 | 250283929600 / 253049241600 |

The disposable SQL Server test endpoint alone used the explicit certificate
trust client option; neither Windows nor server configuration was changed.
