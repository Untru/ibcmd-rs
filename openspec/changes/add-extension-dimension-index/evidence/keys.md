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

## Indexed transition review on 2026-12-16 (#1203)

The two builds each passed all 18 source → CFE → source comparisons.
These include the baseline, a report alone and an unindexed register.
The table covers the other 15 updates per build. Each starts from 1.2.0.4.

| Change in a new seven-dimension register | 8.3.27.2214 | 8.5.1.1150 |
| --- | --- | --- |
| Index on Key1 | 1 shape refusal | 1 shape refusal |
| IndexWithAdditionalOrder on Key1 through Key7, one at a time | 7 shape refusals | 7 shape refusals |
| Index on Key2 through Key7, one at a time | 6 plans and 6 SQL commits | 6 profile refusals |
| Index on Key4 with a new report | 1 plan and 1 SQL commit | 1 profile refusal |

The 16 shape refusals occur in the indexing check. The next 7 reach
the profile check. Each returns an error before the caller receives any
SQL. The test checks the specific cause, the counts and every supported
case individually. An unchanged exported tree and its own CFE yield no
second plan for each of the seven positive controls.

The eight independent 8.3 observations above support the nonleading
permutation. A read-only 8.5.1.1150 comparison of 13 owned registers
found one explicit Index on the first and **only** dimension. The
extension DBNames row had no ByDims allocation. Its SchemaStorage entry
and SQL catalog each had one unique clustered key on the mapped field.
This cannot establish the rule for a register with seven dimensions.
We still need extension DBNames, the schema and ordered physical keys for
a leading Index and additional ordering on both builds, and for a
nonleading Index on 8.5.1.1150. Main-configuration keys cannot fill those
gaps. No profile gained a guessed allocation or key.

### SQL Server 17.0.1165.4

The Windows debug build of `d6e96a548` had SHA-256
`1cbca43bfa51faca0a02ab78a9a37a2c5c5fcad18fb82b902c1586c07cb7052e`.
Run the planner comparison with
`cargo test --locked --no-default-features -p ibcmd-rs --test coverage_round_trip extension_transitions::generated_extension_transitions -- --exact --nocapture`.
That command runs offline. A separate local probe captured the returned
`phase_sql()` after the assertions, with the public 8.3.27.2214
`extensions/restructuring/native-plan.json` initial state. These are
input CFE and committed SchemaStorage row 1 hashes from that run.

| Case | First secondary field | CFE SHA-256 | Schema SHA-256 |
| --- | --- | --- | --- |
| indexed2 | 2 | `392787f3555411be776cdb26e925d295082e56f6f10349b8f6a26896121c66c9` | `42d4ddfb3a49e818b91343dc9a8013b2fd66059f47dd7620d547ce5e51dd5e83` |
| indexed3 | 3 | `afba3a7ad9f4180a9df01e0a46a2535bbb84326277a948a725706adc875a5427` | `2ce95fc7ada2dde191914a16136497342df8b59f02f23485849ef2bbb160d7b8` |
| indexed | 4 | `8d409699653e9817bea376c01faf7bedf4813ca1915e91f0212bd9f9bb0b1d30` | `e2129a6a3f80b426b043ca4be7af5c78f862d8aa403d5aa4e0cc1ebc40d7de23` |
| indexed-report | 4 | `c2e2608c594675e82ece7a254c531ba908a0b70de4bdbb446b4ff2dfad6523eb` | `e2129a6a3f80b426b043ca4be7af5c78f862d8aa403d5aa4e0cc1ebc40d7de23` |
| indexed5 | 5 | `4ed5948a9e098da602eec3b183a97ba82ff291b5587c9706756d70d44211c90c` | `6781c3663677ed4a3eb7e222693964b0a93f9fe6bf43285203d759320442dfc6` |
| indexed6 | 6 | `32b1281f4e548028dbcd0a1b398ea424367dd42e767b7961132e9ab405c31bf2` | `92f684fde05e3bf63d76fa018af26e82ded5fa54e02b6b52d49a9d6882d065c9` |
| indexed7 | 7 | `844a6fd7c91c29c69e97c4378bb4df2775b944bc672a03efb0382a3a29553240` | `43e2213d6d32b830701e4e19f9df2de5b4b39ff0ec5834de549e04167964dc9a` |

For each case the probe created a fresh database with Params,
SchemaStorage, _ExtensionsInfo and _ExtensionsRestruct populated from
the test state. It seeded one row in the existing document table with
the measured column layout. It executed the complete schema phase
inside a transaction and committed. After reconnecting it checked both
name rows and their lengths, schema bytes, the document row including
its rowversion, all 16 register columns and all 14 ascending key
positions with uniqueness and clustering. The clustered key followed
Key1 through Key7. The other key put the selected dimension first and
kept the remaining order.

Two distinct rows persisted. A duplicate key failed. Replaying the
original SQL against the changed state failed with 57500. A fresh
connection saw the original document and both new rows intact. Each
database and its two files were removed and their absence verified.
This proves committed schema publication on SQL Server. The test did
not stage ConfigCAS or activate a full 1C infobase.
