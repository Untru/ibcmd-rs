# Main configuration reset, 2026-12-03 (#817)

> Historical independently measured reference from the former #817 branch.
> Retained for provenance; it is not a fresh live run of #876. The current
> reset uses the reviewed complete held core snapshot and explicit admission.
> See its separate 2026-12-06 evidence for exact current test status.

Native File and SQL Server/PostgreSQL controls use the generated compact
ExternalDataSource standalone on exact 8.3.27.2214 and 8.5.1.1529. No
external data source is connected. On each backend and build we measured
three distinct states: applied configuration with a later ordinary stage,
an already empty stage, and a first stage with no active configuration.

All 18 native cases discard ConfigSave and preserve active Config, Params,
Files, schema and other table rows. The SQL controls also preserve two
unrelated disposable sentinel records and compare every table's complete
raw rows. Repeated native resets preserve all logical rows; native File
reset changes some physical bookkeeping even with no stage. No native
whole-file no-op claim is made.

Immutable native reference receipts:

- File six cases:
  `c1e3b9f3f05014b16038f6363e16c7dfefddd345cfb228c5cece60b98430cb77`.
- PostgreSQL and SQL Server twelve cases:
  `4228059beca8561907b9167263e3e56da51a8374da693142f0030ed30aac19df`.

The sealed earlier binary `bdff3959` (SHA-256
`5eadbaf16559f641772271e3446b666543228fae064cfa047304f7b3717db0ca`)
refuses the command, exit 1, without changing a disposable prepared File.
Permanent File tests cover ordinary and first-stage reset, exact retained
rows and backup, repeat no-op, missing versions and unsupported target
options. The fix is `e79ba85658878b115caff06a18ffa99cf30c3419`; its sealed
candidate SHA-256 is
`f2b82bea17721e99a936dc8329b1f3ab09c0d4033a88094130ce3ebde906862b`.
Candidate runs set PATH empty and remove platform/Java/editor overrides.

All six candidate File cases run on copies of the exact native preimages.
Every table's output logical rows equal the native reset readback.
The verified File writer preserves the exact stage preimage backup when
resetting a nonempty stage; an empty stage creates no backup or file change,
and repeat is byte-identical. Receipt:
`65e4bc253df40351784a6fe072b8c4346391a3944e1facd9d68c207b66ab936a`.

All twelve candidate SQL cases initialize, load and stage using only
ibcmd-rs. Complete before/after and repeat snapshots prove every retained
table's rows and the two sentinel records unchanged. A deliberately
missing versions row and an unexpected ConfigSave DELETE trigger both
refuse on each SQL backend and profile; complete preimages remain exact,
including SQL Server's precommit/rollback path. All owned disposable
databases were dropped after verification.

| Profile | Backend | Candidate receipt SHA-256 |
|---|---|---|
| 8.3.27.2214 | PostgreSQL | `f72da72e26ea7326c156cc383485210b22172f7f45acb73fb19723e3a4400581` |
| 8.5.1.1529 | PostgreSQL | `52d9c0e6579b34fa5f0d9157a0cd26b845c8188bcf6e4ca863139aeac2ca9c46` |
| 8.3.27.2214 | MSSQLServer | `00c32de85f77e088165f5d0e141a1f8a30e360b48f2d31aa26fa3bdf0722c8c2` |
| 8.5.1.1529 | MSSQLServer | `5142ff86086d8336162c5a932a5e32dda9df2bab24c4da0f824d983f00b1e402` |

The PostgreSQL later-stage setup uses own base-free CF bootstrap followed
by own config load. The separate incremental EDS descriptor writer
refused its strict readback before reset was reached; that refusal is not
masked or counted as reset evidence (the failed setup receipt
`de7fc7394568db0229c0ccdd168275e34772802fa5bd251f97b311819368ddb7`
is retained). The native-free reset proof is independent of the stage
creation route, and only complete ordinary stages are admitted.

The focused File reset tests, full native-export-status suite, actual
drop-in integration command matrix, strict OpenSpec validation and physical
adapter policy guard passed. This is the local main reset requirement,
not the extension/remote/authenticated/repair or unrelated apply
acceptance matrix.

## Reviewed physical-part admission

Independent review found that contiguous part numbers and a repeated
DataSize did not, on their own, prove the physical part lengths. The new
File regression ran RED (`truncated stage was reset`) with an otherwise
valid versions inventory and a deliberately overstated non-versions row.
Commit `54108449af0342657bd993699ec79d815070caf9` sums checked actual part
lengths on each staged row (File binary length, PostgreSQL octet length,
SQL Server DATALENGTH), requires the exact declared total, and reads
SQL Server names without narrowing them to nvarchar(128).

The reviewed candidate at clean embedded commit
`0177780053e64f1d5a0ca0416f40b213694cd942`, SHA-256
`66f9a61bc11586984480d641e7af20ae8f0781f892d05c2f5450ceb291471437`,
repeated all 18 positive cases and all 12 SQL refusal cases (missing
versions, truncated non-versions part, and unexpected DELETE trigger on
each profile/backend combination). Every positive and refusal readback
passed, with the complete preimage retained on refusal. All six File
cases still exactly match the native logical table readbacks, the backup
and byte-identical own repeats. Final reviewed receipts:

- File: `077cb8631dd7de011d75d677a1af130530861c14d0e4d9a1d663e7b5abe66e05`.
- SQL: `473705ee9e571cc22314ff7f015baca649d93f1a7a0516a0383ce08e1261a134`.

The full native-export-status suite passed 17 tests (one existing
ignored), including the new truncated-row regression, and the actual
integration command matrix passed with both generation-id and reset.
The staged physical census is checked before a File replacement or
PostgreSQL deletion, and before the SQL Server transaction is committed.
