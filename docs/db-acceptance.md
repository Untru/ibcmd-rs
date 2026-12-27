# Database acceptance for property changes

[Issue #1487](https://github.com/Untru/ibcmd-rs/issues/1487) uses the
[property pilot](../tools/coverage/property_pilot.py) on 8.3.27.2214 (XML 2.20),
8.5.1.1150 and 8.5.1.1529 (XML 2.21). Each engine and build has its own
result. A matching file export alone cannot establish database activation.

## Inputs and prerequisites

Use one accepted project commit for D1, P0 and the B6 database matrix.
Each clean checkout must use the same `tests/fixtures/1c-fixtures` pin.
Keep a build log linking that commit and the build commands to three
separate executable SHA-256 values.

| Artifact | Use |
| --- | --- |
| `ibcmd-rs` CLI | Use the very same verified executable for P0 and every database group. |
| `acceptance_snapshot` | Use the File helper for snapshots and the control record. |
| D1 libtest executable | Measure D1 separately and keep its own digest. |

Verify the latest published release by publication date, including
prereleases and excluding drafts. Check its archive SHA-256 and run the
absolute CLI path with `--telemetry --version`. All database commands use
telemetry. To claim a candidate build, provide the build log for that
exact CLI digest. Neither the CLI version nor the driver checkout proves
which commit produced the executable.

Use Python 3.12+. Live cleanup on Windows uses Windows PowerShell
(`Get-CimInstance`) and exclusive handles. POSIX cleanup requires `psutil`.
The offline tests use only the standard library.

| Engine | Opt-in |
| --- | --- |
| File | Build `cargo build --locked -p ibcmd-filedb --example acceptance_snapshot`. Set `IBCMD_FILE_SNAPSHOT` to the absolute path of `target/debug/examples/acceptance_snapshot[.exe]`. |
| MSSQL | Set `IBCMD_ACCEPT_MSSQL_PORT` for a disposable local SQL Server with `sqlcmd` and integrated authentication. |
| PostgreSQL | Set `IBCMD_ACCEPT_PG_PORT`, `IBCMD_ACCEPT_PG_USER` and `IBCMD_ACCEPT_PG_PASSWORD` for a disposable local server with `psql`. |

Use a dedicated disposable lab. Keep the private scratch directory and
fresh report paths outside both checkouts, with reports outside scratch.
Supply the peak in GiB including other concurrent work. The driver checks
the peak in addition to Windows free-space floors of 10 GiB on C and D and
100 GiB on F when present. Database names and case directories are unique.
No existing database path is accepted.

The pilot uses its clean pinned submodule. The database driver defaults
to that submodule. With `--corpus-repo "$CORPUS_REPO"` it extracts only
the case paths via `git archive` from a local repository containing the
pinned commit. A filtered replay can use this option without changing
the repository's current checkout. The project gitlink in HEAD and the
index must still match.

For a full candidate, supply `--p0` and omit all three filters (`--engine`,
`--build`, `--case`). The driver then requires clean project and corpus
checkouts, including untracked files, and checks the corpus HEAD against
the gitlink even with `--corpus-repo`.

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

For MSSQL place scratch on F. The adapter creates the MDF and LDF directly
in the unique case directory. Before enabling MSSQL, verify the Database
Engine [service SID's file access](https://learn.microsoft.com/en-us/sql/database-engine/configure-windows/configure-file-system-permissions-for-database-engine-access)
for creating, reading, writing and removing those files. Scope any grant
to the isolated case directory. The driver requests mode `0o700` on
creation, so check effective access there. A parent ACL or successful
`SELECT 1` alone cannot establish it. If access is unavailable, stop
MSSQL testing. Never widen permissions on the drive or project tree.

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

Run the pilot separately. Reuse its JSON only with evidence from the same
accepted commit, CLI and fixture pin. Record its SHA-256 with the run log.
Set `--revision` to the full project commit ID and `--sha256` to the CLI
executable digest. Keep the release archive digest separate.

```sh
python -B tools/coverage/property_pilot.py "$BIN" "$PILOT" --sha256 "$SHA256" --require-p0
python -B tools/coverage/db_acceptance.py "$BIN" "$REPORT" --sha256 "$SHA256" \
  --revision "$B6_SHA" --p0 "$PILOT" --scratch "$SCRATCH" --peak-gib "$PEAK_GIB"
```

The report's `source` records the starting project revision and gitlinks.
A full candidate also records `corpus_head` and `clean`. The driver checks
the pilot's CLI version, binary digest and fixture pin against the matrix
and records the JSON digest as `p0.evidence_sha256`. At completion it
rechecks source identity, the executable digest and the supplied pilot
evidence before setting `end_verified` to true. This flag alone says
nothing about row success. Require `passed` for acceptance.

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
`ConfigDumpInfo.xml` files separately. The stage table counts actual tree
comparisons, including mismatches. A case that stops at the initial export
contributes nothing to the staged, active or repeat columns. The refusal
column counts readbacks after rejected inputs. Only the case verdict
confirms a diagnosed refusal and an unchanged database.

The first source difference per group
takes precedence over an unsuccessful case and then a dump information
difference. For an unchecked PostgreSQL import, the summary recognizes
two exact reasons, `SQL import: tree patch` and
`SQL import: tree patch: round-trip mismatch in Catalogs/CovTemplate.xml`.
It never infers a mismatch from the generic reason or prints raw diagnostics.
Only recognized public fixture names are shown. Use the
validated `--build`, `--engine` and `--case` filters in the verified lab.
A case number is meaningful only with its matching case definition.

### Source maps

After integrating [#1476](https://github.com/Untru/ibcmd-rs/issues/1476),
use a clean checkout of the report's exact commit with its pinned fixture
submodule initialized and clean. The report must include matching `source`
metadata and `end_verified=true`. The driver records this clean identity
only for an unfiltered run with `--p0`. Keep the report outside both
checkouts. Render filtered measurements without `--source-maps`.

```sh
python -B tools/coverage/db_acceptance_report.py "$REPORT" --source-maps
```

Keep `revision`, `fixtures` and `binary_sha256` with the tables. For each
build, the historical map counts explicit XML scalars across 146 fields
on 26 owners. The kind map lists reference counts for 49 kinds and separates
`not_run` from `no_reference`. The 438 field/build pairs and saved references
describe source coverage. Database results require separate measurements.

The database table counts `exact`, `refused`, `unchecked`, `failed` and
`not run` separately for each of five fields. These are Catalog
`CheckUnique`, `Autonumbering`, `CodeLength` and `LevelCount`, and CommonModule
`ClientOrdinaryApplication`. The direct matrix leaves 141 fields and 47 kinds
outside its scope. The five fields account for 639 of the 657 planned rows.
The remaining rows cover nine comment controls and nine `CovCombined`
operations. P0 keeps its own totals.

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
| 72 | Validate the base and CovCombined inputs before opening the adapter. Track extension publication separately. |

A full matrix has 73 rows per group and 657 rows overall.

Cases 40–64 request selected Catalog compilation. That accounts for 75
planned rows across the three File profiles. When the File backend reports
this operation as unsupported, the driver checks that the staged state
is unchanged and records `unchecked`. A changed state or failed cleanup
fails the case.

### Case 72 extension inputs

For each of 8.3.27.2214, 8.5.1.1150 and 8.5.1.1529, pair `input/base`
with `native/CovCombined` under that build's
`coverage/<build>/extensions/combined-real-world/`. The driver checks
`manifest.json` before opening the adapter. The requested build must
match `evidence.platform_version`. Both the evidence and the
`CovCombined` variant must have status `platform_proven`. Check the eight
base files against `proven_inputs_sha256["input/base"]` and all 55 native
extension files against the variant's file list and SHA-256 digests.

All three catalogs have `CodeLength` 9. The adopted `CovBase` must declare
`ObjectBelonging` as `Adopted` and link through `ExtendedConfigurationObject`
to the actual UUID of `input/base/Catalogs/CovBase.xml`. The extension's
own `Cov_Own` has no such link. Each validated row records two objects.
Paths are relative to `native/CovCombined`.

| Object | `path` | `uuid` | `code_length` | `base_uuid` |
| --- | --- | --- | --- | --- |
| `objects.Adopted` | `Catalogs/CovBase.xml` | `47735296-34a3-5246-a45b-69f19c61b48a` | 9 | `193974b9-daaa-5b64-9d7e-cf3491c0991d` |
| `objects.Own` | `Catalogs/Cov_Own.xml` | `5cc05c17-3d84-5275-a6f2-39139fd5fbd0` | 9 | `null` |

For an input check without a database, leave `IBCMD_FILE_SNAPSHOT` unset.
Use the full driver checkout commit as `DRIVER_SHA` and a fresh report path.
With a local corpus repository containing the pin, omit `--build` to cover
all three pairs in one filtered run.

```sh
python -B tools/coverage/db_acceptance.py "$BIN" "$CASE_REPORT" --sha256 "$SHA256" \
  --revision "$DRIVER_SHA" --corpus-repo "$CORPUS_REPO" \
  --scratch "$SCRATCH" --peak-gib "$PEAK_GIB" --engine File --case 72
```

An invalid pair yields `failed` before database creation. With valid inputs,
an unavailable adapter or missing extension support yields `unchecked`
when cleanup succeeds. In both cases `states` and `exports` stay empty.
Inspect the JSON rows even though the filtered run exits 1. The current
adapters lack extension support. Acceptance still requires an exact
extension export and an unchanged active base after publication.

The adapter-level `create` operation for this case accepts
`objects.Adopted.base_uuid`. The base contains three catalogs with the
same column layout. To seed the empty `CovBase`, both File and SQL use
the `acceptance_snapshot` helper from `IBCMD_FILE_SNAPSHOT`. It resolves
the base UUID in the main `Params/DBNames` and validates the allocation
ledger. Only a single complete part numbered zero is supported. The
adapter must find exactly one matching `_ReferenceN` table and verify
its layout before insertion. File resolves the UUID again on each read.
SQL passes the compressed bytes on stdin and receives only the number.
The driver skips creation while extension support is unavailable.

Run the bootstrap lookup tests without a database using
`cargo test --locked -p ibcmd-filedb --example acceptance_snapshot`.

### Publication and refusal

For cases 0–71, each adapter inserts a control record into the single
empty catalog after the initial apply. The File helper reads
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

For an invalid edit the adapter checks the diagnostic for the requested
field. File full imports have one exception. When the sole edit removes
`CheckUnique` from `CovTemplate`, the adapter checks the actual omission
and the exact round-trip refusal for that catalog alone. The same message
can occur with a present value. It proves rejection of that tree and
does not establish a platform rule for missing fields. An empty element
does not qualify for this exception. For a full File or PostgreSQL import
of an empty catalog scalar, the compiler must identify that exact field
with `expected one scalar`. The driver checks that the requested element
occurs once and is empty, with no attributes or child elements.

For a selected File Catalog, the error must identify the requested
field and be followed by the file-import failure summary alone. The
adapter checks the selected path, Catalog name and actual XML. A missing
property requires an absent tag. An empty scalar requires one empty
element with no attributes or children. An unsupported descriptor still
yields `unchecked`.

The driver requires an unchanged snapshot, including
pending data, and an unchanged active export. An unexpected command error or unsupported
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
