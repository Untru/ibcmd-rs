# Live SQL first owner, static registry, enumeration and DefinedType acceptance

Own candidate `4f2db5c1c7866763377e47ce84867a93c517d65a`, binary SHA-256
`b77c4e22752f2f501252a54bd3b0d22f62c9eb2dfbc0afccaeafbf21f7e383df`;
PostgreSQL 18.1 and SQL Server 17.0.1155.3 local, exact target profiles.
The candidate's PATH was empty and settings isolated. No native tool ran.
The same pinned public clean-room fixture rules as the File tests generated
the ordinary Catalog/Document attributes (text, Boolean, decimal, date,
UUID, ValueStorage, typed references, composite and DefinedType aliases),
two tabular sections with typed members, four additional reference-owner
catalogs, four DefinedTypes, 14 or 17 descriptor-only registry objects,
and one empty/one populated Enumeration. The latter three value UUIDs
deliberately differ from their sort order. The standard module and scalar
resource fixtures were retained. No application configuration was copied.

| Backend | Profile | Separate XML, CF create, combined XML | Export files | SQL app tables | exact enum rows |
| --- | --- | --- | ---: | ---: | ---: |
| PostgreSQL | 8.3.27.2214 | PASS all three | 39 | 10 | 3 |
| PostgreSQL | 8.5.1.1529 | PASS all three | 42 | 10 | 3 |
| MSSQL | 8.3.27.2214 | PASS all three | 39 | 10 | 3 |
| MSSQL | 8.5.1.1529 | PASS all three | 42 | 10 | 3 |

Every comparison used exact SHA-256 of each source file other than
ConfigDumpInfo generation. Query `export info` reproduced the exact active
inventory file; status, object query, check and repeated apply passed.
For all three separate databases in each cell, the table names, ordered
physical columns (SQL-native types, length/precision/scale/nullability) and
row counts matched. Five Catalog relations, two tabular section relations,
two Enum relations per cell. Enum rows matched independent expected binary
octet order and sequence, not just count: `8899AABBCCDDEEFF4677445500112233|0`,
`923456789ABCDEF043217654FEDCBA98|1`, `99AABBCCDDEEFF004788556611223344|2`.
Config/ConfigSave/Params = 41/0/23 (27) or 44/0/23 (85).
Existing File verification and isolated negative tests remain applicable.
The live run proves first publication only, not arbitrary subsequent
structural changes or registration/recovery.

Cleanup: twelve unique disposable SQL databases (six PostgreSQL, six MSSQL)
removed and verified absent; all twelve MSSQL MDF/LDF files absent. Four own
scratch roots (154,616,370; 154,658,398; 154,000,751; 154,043,656 bytes)
removed and verified absent immediately. Below are exact free bytes before
and after each run; concurrent builds account for unrelated changes.

| cell | C before / after | D before / after | E before / after | F before / after |
| --- | --- | --- | --- | --- |
| PG 27 | 28441882624 / 28367532032 | 33262780416 / 33262780416 | 270439395328 / 270472409088 | 242572107776 / 242389225472 |
| PG 85 | 28444966912 / 28444454912 | 33262780416 / 33212448768 | 270472409088 / 270488645632 | 242381733888 / 242245345280 |
| MSSQL 27 | 28444901376 / 28444409856 | 33262780416 / 33262780416 | 270472409088 / 270488645632 | 242252365824 / 242403418112 |
| MSSQL 85 | 28444409856 / 28203577344 | 33262780416 / 33262780416 | 270488645632 / 270488121344 | 242403401728 / 242404630528 |

The PG 27 harness printed PASS and completed cleanup; its outer environment
cleanup returned exit 1 because the inner harness had already removed
PGPASSWORD. The later wrapper explicitly checks presence before removal;
the other three process exits are zero. The own operations and postimage
checks in all four cells passed.
