# Database acceptance for property changes

[Issue #1487](https://github.com/Untru/ibcmd-rs/issues/1487) uses the
[property pilot](../tools/coverage/property_pilot.py) on 8.3.27.2214 (XML 2.20),
8.5.1.1150 and 8.5.1.1529 (XML 2.21). Each engine and build has its own
result. A matching file export alone cannot establish database activation.

## Inputs and prerequisites

Use the same clean revision and executable as the B6 measurement, the pinned
public `tests/fixtures/1c-fixtures` checkout and a dedicated disposable lab.
Verify the current published release, including prereleases, its archive
SHA-256 and the absolute executable's `--telemetry --version` before use.
Record the build provenance separately. A version string cannot establish
which commit produced a binary. All database commands use telemetry.

Use Python 3.12+. Live cleanup on Windows uses Windows PowerShell
(`Get-CimInstance`) and exclusive handles. POSIX cleanup requires `psutil`.
The offline tests use only the standard library.

| Engine | Opt-in |
| --- | --- |
| File | Build `cargo build --locked -p ibcmd-filedb --example acceptance_snapshot`. Set `IBCMD_FILE_SNAPSHOT` to the absolute path of `target/debug/examples/acceptance_snapshot[.exe]`. |
| MSSQL | Set `IBCMD_ACCEPT_MSSQL_PORT` for a disposable local SQL Server with `sqlcmd` and integrated authentication. |
| PostgreSQL | Set `IBCMD_ACCEPT_PG_PORT`, `IBCMD_ACCEPT_PG_USER` and `IBCMD_ACCEPT_PG_PASSWORD` for a disposable local server with `psql`. |

Use an existing private scratch directory and new report paths outside that
directory. Supply the peak in GiB including other concurrent work. The driver
checks the peak in addition to Windows free-space floors of 10 GiB on C and D
and 100 GiB on F when present. Database names and case directories are unique.
No existing database path is accepted.

The default input is the clean pinned submodule. For a separate local
1c-fixtures repository, append `--corpus-repo "$CORPUS_REPO"` to the
database command. The driver checks the project's committed and indexed
gitlinks and requires that exact commit in the other repository. It uses
`git archive` for the case paths only. No checkout changes are needed.
This option applies to the database driver. The earlier pilot measurement
uses its own pinned submodule.

## Windows SQL lab

Use a separate Windows environment with a disposable instance, no user
databases and no connections to other instances. Work from the repository
root in a fresh PowerShell process. Keep all overrides local to that process.

1. Select the approved client for the engine. Put its directory first on the
   process `PATH`. Check the executable found by Python against the approved
   path and package digest. The [SQL adapter](../tools/coverage/db_acceptance_sql.py)
   uses `shutil.which`, so a shell alias cannot select the client.
2. Obtain the port and server process ID from the isolated instance's
   launcher. Before enabling the adapter, check the listener with
   `Get-NetTCPConnection -State Listen -LocalPort $LabPort`. Verify that the
   listener binds only to loopback and its `OwningProcess` matches the
   expected ID. Check the image against the lab launcher using
   `Get-CimInstance Win32_Process -Filter "ProcessId=$LabPid" -Property ExecutablePath`.
   Stop on a missing, forwarded, shared or ambiguous listener.
3. Set only the selected engine's variables from the table above. The port
   must be a decimal integer from 1 to 65535. Use Windows authentication for
   MSSQL. Inject the PostgreSQL secret through the lab's protected environment.
   Keep it out of command arguments, shell history and reports.
4. Start with one row by appending `--engine MSSQL --build 8.3.27.2214 --case 15`
   or the corresponding `--engine PostgreSQL` selection. The adapter first
   runs `SELECT 1` in the administrative database (`master` or `postgres`).
   This checks connectivity. The same run proceeds directly to creation.
   Never use the driver to discover servers or test an unknown instance.

Check client resolution and the offline driver contract without opening a
database connection. Run the relevant client check for each enabled engine.

```powershell
python -B -c "import shutil; print(shutil.which('sqlcmd'))"
python -B -c "import shutil; print(shutil.which('psql'))"
python -B -m unittest discover -s tools/coverage -p 'test_db_acceptance*.py'
```

Each SQL allocation uses a new `ibcmd_accept_<uuid4 hex>` database. The adapter
requires a successful `CREATE DATABASE`, the current owner and a stable
database GUID (MSSQL) or OID (PostgreSQL). **Never issue `DROP DATABASE`
after an uncertain create**, including a timeout, collision or failed
identity check. Stop and reconcile the recorded `sql_name` with the lab
owner. A matching name alone does not authorize cleanup.

For a confirmed database the adapter checks its identity, requires zero
active sessions, rechecks identity and verifies absence after removal.
`sql_removed: false` fails the row and stops the matrix even when the
directory was removed. A null value supplies no removal evidence.

## Run and replay

The pilot report must come from the same executable and fixture revision.
Reuse the report when available. Run the pilot separately from the database
matrix. Use the executable digest for `--sha256` after verifying the release
archive separately. `--revision` is the full B6 commit ID.

```sh
python -B tools/coverage/property_pilot.py "$BIN" "$PILOT" --sha256 "$SHA256" --require-p0
python -B tools/coverage/db_acceptance.py "$BIN" "$REPORT" --sha256 "$SHA256" \
  --revision "$B6_SHA" --p0 "$PILOT" --scratch "$SCRATCH" --peak-gib "$PEAK_GIB"
```

To reproduce a row, repeat the last command with a fresh report and append
its `replay` arguments, for example `--engine File --build 8.3.27.2214 --case 15`
for a full CheckUnique change and `--case 16` for its omission. A filtered
run or a missing pilot report leaves overall acceptance incomplete (exit 1).
The driver recalculates P0 from the per-case records and checks the three
saved CF hashes against the manifests. P0 has 48 catalog edits, 24 module
edits, three comments, 256 native XML files and 33 creations each for CF
and File. Exact reverse loads must recover the prior tree on all 15 saved
CF edits. Database rows have separate denominators.

## Public report

Keep the raw JSON inside the lab. It contains cleanup paths and may include
diagnostics. Render the JSON with the matching driver revision. The
[renderer](../tools/coverage/db_acceptance_report.py) writes Markdown to
standard output and does not contact the database.

```sh
python -B tools/coverage/db_acceptance_report.py "$REPORT"
```

The first table shows all nine build and engine combinations. `not run`
counts cases absent from this report. `unchecked` counts attempted cases
with unavailable evidence. Coverage measures the number of recorded rows.
Even complete coverage can have a false driver verdict. P0 has its own
measured counts, targets and saved CF reversals. Missing counts stay unknown.

The second table sums file differences over all compared exports. Its last
five columns count equal, absent on both sides, added, removed and changed
`ConfigDumpInfo.xml` files separately. The first source difference per group
takes precedence over an unsuccessful case and then a dump information
difference. Only recognized public fixture names are shown. Use the
validated `--build`, `--engine` and `--case` filters in the verified lab.
A case number is meaningful only with its matching case definition.

## What each row proves

The property cases take two languages, one catalog and one common module from
`coverage/<build>/combined/native` using `small_tree`. The explicit zero
case uses the description-only catalog for both endpoints. A valid
selected edit also changes an unselected descriptor in the request so an accidental full
replacement is visible.

| Cases | Operation and evidence |
| --- | --- |
| 0–10 | Create and apply each explicit pilot input. Compare the complete active export. |
| 11–14 | Select the module descriptor, changing or omitting ClientOrdinaryApplication from each prior state. |
| 15–64 | Use the catalog presence cases for full and selected replacement. Exercise both directions, zero, omissions and empty scalars. |
| 65–68 | Replace the module with both Server settings and both directions of ClientOrdinaryApplication. |
| 69 | Replay the pilot comment control as a full database edit. |
| 70–71 | Omit ClientOrdinaryApplication in a full replacement from each prior value with Server enabled. |
| 72 | Use the matching `extensions/combined-real-world/input/base` and `native/CovCombined`. Require own and adopted UUIDs, an exact extension export and an unchanged base. |

A full matrix has 73 rows per group and 657 rows overall. The current
adapters have no extension operation. Case 72 therefore stays `unchecked`
when the adapter is available and cleanup succeeds. Full acceptance is
still open.

### Publication and refusal

After the initial apply, each adapter inserts a control record into the
single empty catalog in the synthetic configuration. The File helper reads
the seed image from a read-only stream, writes a fresh copy and verifies
the record and the catalog indexes. No extra marker table is added. Each
File snapshot also covers the database file, its backup if present, the
generation and the two configuration tables.

For a valid edit the active fingerprint must stay stable during staging.
The pending fingerprint must change and the staged export must match the
intended tree. Apply must change the active state and restore the pending
fingerprint to its baseline. Read the active configuration through
a database CF save followed by export. Repeat the request and verify
an unchanged snapshot and active export. A successful staged export alone
does not establish publication.

For an invalid edit the adapter must diagnose the requested field. The
driver requires an unchanged snapshot, including pending data, and an
unchanged active export. An unexpected command error or unsupported
operation cannot count as a verified refusal. These controls follow the
project's current contract. They supply no independent platform reference
for omitted fields.

Each completed comparison records the first differing relative path,
expected and observed hashes, and missing, changed and extra counts. The
driver records the input UUID and hashes of the marker and snapshots when
available. The UUID is also covered by the descriptor bytes.

| Result | Evidence |
| --- | --- |
| `exact` | The requested operation and its checks succeeded. |
| `refused` | The expected refusal and preservation checks succeeded. |
| `unchecked` | The operation or required evidence was unavailable. |
| `failed` | A verification, command or cleanup failed. |

### Cleanup and acceptance

The adapter exits before the driver verifies the case directory's identity,
owner, links, active processes and exclusive access. The driver checks
absence after deletion and records bytes and free space. Inspect
`cleanup.status` independently of the database result. It must be
`removed`. A SQL row also records `sql_name`, `sql_bytes` when available
and `sql_removed`. Directory removal cannot prove database removal.

An incomplete workspace cleanup or a false SQL removal flag fails the row
and stops the run. Inspect the retained evidence before retrying in a fresh
workspace. Only the complete nine-group matrix with successful P0 and all
rows `exact` or `refused` can pass.

## Scope of SQL evidence

The SQL adapter checks the marker row and hashes all rows in the synthetic
database's `dbo` or `public` tables, including `Config` and `ConfigSave`.
A selected change with pending rows must include the requested descriptor
UUID. The active export comes from the saved database configuration.
The staged export reads the pending configuration. These observations
cover the selected profile and operation only.

Keep the separate [SQL Server first-install report](evidence/covcombined-sql-first-install.json)
outside the property counts. Treat it as historical evidence. Its runner
ignores the adapter's port variables and omits the required `--telemetry`
flag. Do not use that runner for this matrix.

| First-install status | Meaning |
| --- | --- |
| `blocked` | A prerequisite or verification failed. |
| `refused` | The installation or first apply was rejected and the retention checks passed. Installation remains unproven. |
| `passed` | Installation, activation, data checks, update and repeat succeeded for this route. |

The historical report records two blocked routes on 8.3.27.2214 and four
refused routes across both 8.5.1 builds. All six have `update` and `repeat`
set to `not_run`. First-install acceptance requires both XML and CFE routes
to pass on each build. Those SQL Server observations provide no PostgreSQL
or File coverage.
