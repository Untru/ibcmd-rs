# SQL Server reversible rowversion holding relation witness (#817)

`python -B tools/own-enum-order-mssql.py --switch-probe --execute
--confirm-owned-targets` ran against a fresh owned SQL Server database in
the F: laboratory. A clean candidate at `5f63e16ba` was used only to bind
the runner identity; the probe used ordinary integrated-auth SQL and no
platform configuration executables. See the official SQL Server
[`ALTER TABLE`](https://learn.microsoft.com/en-us/sql/t-sql/statements/alter-table-transact-sql)
and [`ALTER SCHEMA`](https://learn.microsoft.com/en-us/sql/t-sql/statements/alter-schema-transact-sql)
contracts: SWITCH requires compatible storage, whereas transferring the
original object between schemas drops its associated permissions.

Two authored rows with binary reference values and actual rowversion
columns were inserted into a table with a clustered primary and a
nonclustered secondary index. A schema-compatible empty relation in a
private schema received the source allocations through SWITCH. The public
object remained in place. The candidate projection copied converted rows
back into the public relation, with server-generated new rowversions.
After committing that stage, a separate transaction removed the copy and
switched the untouched retained allocations back.

| Witness | Result |
| --- | --- |
| Original row values and rowversion bytes after inverse | exact |
| Public table object ID after inverse | exact |
| Original partition ID and HOBT identity after inverse | exact |
| Public table `modify_date` after inverse | changed |

The experiment does not yet establish a full catalog inverse or implement
SQL Server Enum publication. The measured `modify_date` mutation must be
handled specifically for the affected table while retaining the full
catalog and security proof for unrelated objects. The holding schema and
test table were removed, then the unique database was dropped and verified
absent. The run retained only compact logs and manifests.

- Manifest SHA-256 `aef45adf8c35d5cc5f29e4fbd6c5635b7478b628ab0199d3b3614c98b4ed1acc`.
- Receipt SHA-256 `6109e4fe808d7e0862d89e8e2a9fd5eae194a44bc1a82182a6739da772aeb5bb`.
- Console log SHA-256 `51bfea84d15d1d16a4524e48ecf83265cd638325741bb11c5c81c6c9528fce08`.
