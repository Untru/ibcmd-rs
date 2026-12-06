# PostgreSQL config save

> Historical evidence from the original #821 implementation, commit
> `4a9ae99a3f42b29f5d5d414a14b8e8a73d136d60`. The current #873 integration
> must be verified independently; the measurements below are not a new run.

## Integration verification (#873, 2026-12-06)

- RED on the exact #869 combined foundation (`1e539c6a1`):
  `cargo test --locked --offline -p ibcmd-rs --test integration dropin_cli::postgres_save_validates_its_target_and_preserves_prior_output --no-default-features`:
  exit 1, former PostgreSQL routing refusal (expected target validation).
- Recovered the route and the reviewed read receipt logic from `4a9ae99a3`,
  `2efe3c644` and `e93a51a71`, adapting it to the snapshot transaction marker
  already integrated in #869. A positive result requires the same held
  transaction and matching command receipts/row counts through COMMIT.
- `cargo test --locked --offline -p ibcmd-dump --lib postgres_infobase`:
  22 passed, including both save selections, lock ordering, read failures,
  rollback, invalid table admission, and unconfirmed statement completions.
- Normal owned Source write regression failed first at a valid decoded text
  ratio of 1,785,856 / 8,851 bytes with the bounded writer; the exact same
  original packed bytes subsequently passed Source publication and reopen.
  The bounded research API still rejects that input, and cancellation,
  malformed payloads, collisions and existing output remain protected.
- `cargo test --locked --offline -p ibcmd-core -p ibcmd-v8 -p ibcmd-cf --lib`:
  317 passed (37 CF, 240 core, 40 V8).
- `cargo test --locked --offline -p ibcmd-dump --lib config_save`: 4 passed.
- Actual CLI (`PATH` empty) `dropin_cli::postgres_save`: 2 passed. A synthetic
  loopback PostgreSQL read-only endpoint supplied complete packed inventories
  from retained CF fixtures for 8.3.27.2214 and 8.5.1.1150. All four combinations
  (main and `--db` per profile) produced exactly the expected name/packed-byte
  maps; active-only never selected ConfigSave; COMMIT was confirmed.
- Existing `cf_config_save::` integration: 5 passed. Both existing public File
  save regressions (active and completed stage) passed unchanged. Scoped
  `cargo clippy --locked --offline -p ibcmd-core -p ibcmd-v8 -p ibcmd-cf -p ibcmd-dump --lib --no-deps -- -D warnings`, strict OpenSpec, format and
  physical-adapter policy all passed, with the existing policy inventory intact.
- Live PostgreSQL access is not configured for this integration run; no new
  live database or native-tool measurement is claimed here.

## Scope and ownership

Open issue searches for PostgreSQL save found #817, assigned to Untru, and
no separately owned active save implementation. The original #352 writer
work is closed and accepted. #803 remains the separate PG parity matrix;
editor issues #376/#382 do not implement this route.

PostgreSQL save now selects the existing `postgres_infobase` provider through
`ConfigSaveRequest`. The existing `OfflineRows` publication logic resolves
active/staged rows, generations and parts; the existing CF writer validates
and atomically publishes the file. No new SQL emulation, provider, T-SQL
translation, runtime dependency, native process or vendor adaptation is added.
Existing File/MSSQL request constructors select no PostgreSQL target.

The provider retains actual Config names from the same snapshot separately
from the published view. Consequently a completed stage cannot hide an
unfinished operation in stored Config. Default save uses the completed main
configuration; `--db` reads Config only. Incomplete staging retains the
shared File/MSSQL active-configuration fallback.

Save reads use one repeatable-read, read-only transaction. Selected public
inputs take ACCESS SHARE locks before the first snapshot SELECT, with
search_path pinned to the public storage schema. This also protects against
DDL/TRUNCATE between table reads: repeatable read alone does not cover the
TRUNCATE MVCC exception. PostgreSQL documents both that exception and the
need to lock before the first snapshot read. See [TRUNCATE](https://www.postgresql.org/docs/18/sql-truncate.html)
and [LOCK](https://www.postgresql.org/docs/18/sql-lock.html). `--db` locks only
Config. All data is retained by the existing in-memory row owner before
the read transaction ends; output publication then uses the common atomic
CF writer, preserving prior output on failure.

## Evidence

The actual CLI first failed with the PostgreSQL save routing refusal,
exit 1, while a prior output file remained intact. After implementation,
all candidate calls ran with an empty PATH on disposable owned clones.
No new native oracle was run and retained source references were unchanged.

The synthetic source contains two catalogs, a document, a language and a
common module. Applied source has module body 42; a complete unapplied
stage changes it to 43, so the two save modes cannot accidentally pass by
selecting the same configuration.

| Profile | Save mode | Selected body | Files after CF load/export | Files after own apply/export | Missing / extra / changed |
| --- | --- | ---: | ---: | ---: | --- |
| 8.3.27.2214 | default main | 43 | 8 | 8 | 0 / 0 / 0 |
| 8.3.27.2214 | --db | 42 | 8 | 8 | 0 / 0 / 0 |
| 8.5.1.1150 | default main | 43 | 8 | 8 | 0 / 0 / 0 |
| 8.5.1.1150 | --db | 42 | 8 | 8 | 0 / 0 / 0 |

Comparison includes every file, including ConfigDumpInfo.xml. Repeated save
to the same file is byte-identical. The source's configuration, stage,
service and schema row/header digests remain unchanged.

Both profiles additionally passed:

- `--db` on an empty database fails and preserves a prior file.
- Stored Config `commit` is refused for both modes despite a completed
  valid stage; prior output and original source survive.
- A corrupt stored module payload is refused by CF validation, preserving
  prior CF bytes and the source; the test restores exact original row data.
- An output handle that denies replacement causes a real late rename
  failure after writing the complete new CF; prior CF bytes survive and the
  temporary CF is removed.
- Incomplete ConfigSave falls back to the exact active CF.
- `--db` succeeds while another session holds ConfigSave ACCESS EXCLUSIVE,
  producing the byte-identical active CF.
- Main save waits at its initial input lock while an exclusive writer
  changes staging, then saves one complete post-commit active state. The
  separate test writer restores exact source rows/headers afterward.

## Checks and remaining work

- PostgreSQL provider unit tests: 11 passed, including save lock/snapshot
  order, active-only selection and read-error rollback.
- Existing CF save integration suite: 5 passed.
- New PostgreSQL CLI target-validation/prior-output regression: 1 passed.
- Existing unfinished-operation writer gate unit: 1 passed.
- `cargo clippy --locked -p ibcmd-dump --all-targets -- -D warnings`: passed.
- Root build with locked dependencies and no default features: passed.
- Physical-adapter policy guard: passed, baseline unchanged.
- OpenSpec strict validation: passed.

The private immutable manifest records binary/source identities, CF and
all-file export digests, failure reports and concurrency results. This
historical evidence covers only the missing PostgreSQL save route. #817 and #803 retain their
remaining acceptance; existing-config apply, structural changes and the
complete application/corpus matrix are not claimed by these save cycles.
