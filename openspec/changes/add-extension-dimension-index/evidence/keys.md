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
