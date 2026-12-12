# Indexed information registers

Read-only comparison on 2026-12-12. The active XML was exported using
ibcmd-rs 7c76d576f on the 8.3.27.2214 profile. No native executable was used.
Join each ordinary indexed dimension by UUID to its Fld and ByDims entries
in the extension ledger. Require an independent nonperiodical register with
exactly one dimension set to Index. Compare the two declared keys in
SchemaStorage with the unique clustered and unique nonclustered physical
columns in SQL key order. Count every match in this population.

| Dimensions | Indexed ordinal | Matches |
| --- | --- | --- |
| 2 | 2 | 2 |
| 3 | 2 | 1 |
| 3 | 3 | 2 |
| 4 | 2 | 1 |
| 6 | 6 | 1 |
| 9 | 9 | 1 |

All eight keys moved the indexed dimension to the front, preserving the
remaining order. Five ByDims numbers followed the last current field
immediately. Three retained allocations were nonadjacent. A second check
on the main schema selected unique ByDims keys composed solely of Fld
members and their unique nonclustered numbered ByDims peers. The same
permutation held in 308 cases including 55 single-string leading fields.
None duplicated the first dimension. These are stored observations.
The public seven-dimension transition is synthetic and has no paired
platform publication. No application object or UUID is included.

The generated seven-dimension transition first reproduced the planner
refusal. With the new allocator all six nonleading positions produced
the expected alternate key on 8.3.27.2214. Applied the generated table
and both index declarations for position four to an empty disposable
SQL Server 17 database inside a rolled-back transaction. All fourteen
key positions, uniqueness and clustering flags matched the plan.
The database was removed and its absence checked. This exercised the
generated DDL in isolation, without publishing the extension.

## Combined change and database check

On 2026-12-12, the Windows build of e8749f1a6 passed both whole-tree
`mssql-load-extension --dry-run` checks on 8.3.27.2214 and 8.5.1.1150.
Both ConfigCAS and ConfigCASSave retained their row counts and SQL checksums.
These aggregate checks are not a cryptographic identity proof. No live
application update was executed. The 8.5 case has no such indexed dimension.

The new synthetic transition combines the indexed register with an own report.
The initial extension is 1.2.0.4. The generator derives 1.2.0.21 from
its indexed variant 1.2.0.7. The profile tests compile the CFE, read it back and compare the source files.
A change to an existing WS definition is checked independently. Its addition,
removal or an unrecognized WS body must still fail.

On SQL Server 17 the full schema phase from the combined transition ran in
a disposable 16 MiB database. The test populated the four service tables
from the public plan's initial state and checked exact byte lengths and
contents for both name ledgers and the new schema. All fourteen positions
in the unique clustered and unique nonclustered keys matched the plan.
Changing the target names row after planning yielded error 57500. The
transaction was rolled back, and the database and scratch files were
removed. This check covers the generated schema phase, not the remaining
staging and activation transaction.
