# CovCombined first installation on SQL Server (#1204)

## Reproduction

Use an isolated Windows lab with local SQL Server (Windows authentication,
permission to create and drop disposable databases), sqlcmd, PowerShell 7
and Windows PowerShell, Python 3.12 and the exact platform server tools
under C:/Program Files/1cv8. The local lab trusts the SQL server certificate.
A successful session also needs the matching registered COM connector.
The runner never changes COM registration. A missing or mismatched connector
blocks that build. Do not run against a shared instance.

From the repository root in PowerShell 7, with the fixture submodule at
9eaf4a6ad1fc305f10e448415b59f9a3ef654deb, use a fresh directory.
Only the input generator from #841 is used. Inspect it before executing.

```powershell
$lab = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid()))
git fetch origin pull/841/head
git show b43a94b5b89320aadd103cfcbf23de0963ebd06b:tools/coverage/prepare_sql_extension_first_install.py | Set-Content "$lab/prepare.py" -Encoding utf8NoBOM
python -B "$lab/prepare.py" --corpus tests/fixtures/1c-fixtures --output "$lab/cases"
python -B -m unittest discover -s tools/coverage -p test_sql_first_install.py
cargo build --locked --no-default-features -p ibcmd-rs
python -B tools/coverage/check_sql_first_install.py --exe target/debug/ibcmd-rs.exe --inputs "$lab/cases" --report "$lab/result.json" --live-local-sql
$LASTEXITCODE
sqlcmd -S localhost -E -C -Q "SELECT COUNT(*) FROM sys.databases WHERE name LIKE 'ibcmd1204[_]%'"
```

The report must be new. Exit 0 requires all six runs to pass.
Inspect runs[].commands, initial, after_truncated, final, database_removed,
scratch_removed and (where applicable) unregistered before discarding the
generated inputs. Never publish raw diagnostics or local paths.

## Reading the phase report (#1510)

Use the executable SHA-256 to identify the build. Its version string alone
may be shared by multiple commits. Each run binds the input hashes and
applied base export to a sequence of observations on one disposable database.

- `initial_state` precedes the truncated CFE control.
  `after_truncated_state` must match it. The control is confirmed only
  when the reader reports the attempted 16-byte header read at offset zero
  from the eight-byte input. Other refusals leave `truncated_control`
  unconfirmed. They do not suppress the independent installation result,
  but the aggregate check cannot pass. Older receipts lacking this field
  do not establish which check rejected the input.
- `phases.before_import` and `phases.after_import` surround the actual XML
  import or CFE load. A successful import may leave pending work. The report
  records this state before attempting apply.
- `phases.after_apply` exists only if the runner reached apply and obtained
  the observation. Check `commands` for the attempted operations and exits.
- `install_evidence.status` distinguishes `refused_before_apply`,
  `refused_at_apply`, `unconfirmed` and `verified`. Check the overall run
  separately for the subsequent update and repeat. A refusal is never a pass.

The generation fingerprint belongs to the main configuration. Extension
generation is reported as unconfirmed. These observations on a private lab
do not constitute a transactionally locked snapshot. On 8.3.27.2214 the
runner also creates a control item in CovBase and checks its reference,
code, description and deletion mark in fresh COM sessions. A failed seed
leaves the data check unconfirmed. Other builds have no such main-item
control. The separate extension session requires a successful activation.

### Negative check on 8.3.27.2214

On 2026-12-26, the Windows release v0.0.14-alpha (3eaf18994, executable
SHA-256 `116e579d6b849571230fb0e2ddcc48b371ab4908ccba7abc1cddfc3e55371b94`)
ran against SQL Server 17.0.1165.4 with public fixtures e8f9acadd.
The check invoked `attempt` separately for each route with a disposable
database context that pinned both database files to the lab volume and
checked ownership, connections and removal. It used the eight base files,
55 extension files and the matching CovCombined 1.2.0.7 archive. All CLI
invocations included `--telemetry`.

| Input | Refusal | Phase | Main control |
|---|---|---|---|
| XML | extension_not_found | refused_before_apply | verified |
| CFE | not_registered | refused_before_apply | verified |

Both runs rejected the truncated control. Each created a CovBase item and
read it back in two new COM sessions, after the truncated input and after the
complete input. Its UUID, code, description and deletion mark survived.
The main configuration fingerprint and generation were stable, Config had
11 rows and the other seven tracked tables stayed empty. Registrations,
databases and working files were removed. A preliminary CFE run failed to
seed the control and was excluded. The PowerShell getter now returns the
collection manager as a single object.

On 2026-12-27 the same two routes were repeated with the reader control
from `fffb66e90` and the release executable above. Both reports recorded
`truncated_control=confirmed`. The two error lines matched the original
eight-byte control byte for byte (SHA-256
`85adb639ee4fe7dde9c5acf90c7e84a25ce7a6119bec147997e343720d09f4fd`).
The optional diagnostic upload offer follows those lines and varies per
run. No upload was performed. For each route all four observations
matched, including the control item and the main generation. The complete
inputs were again refused before apply as shown in the table.

Neither route reached first apply, activation or update. The post-import
pending state and an apply refusal have offline unit coverage only.

## Scope

Each route creates its own main configuration, checks the applied profile
and exported UUID and compatibility, then checks the empty extension list
and SQL counts. An eight-byte CFE prefix must fail without leaving a stage.
The private cluster registers only the disposable infobase. Only ibcmd-rs
reads and writes configuration sources. No preinstalled extension is used.

The synthetic update keeps UUID e92fd4be-3b03-59b8-b7d8-e34337e1cd78,
changes Configuration.xml and Cov_ExistingDoc (RegressionTag), and adds
Cov_VerifiedAddition and Cov_VerifiedRegister. For each profile, offline
export of the pinned 1.2.0.7 CFE matched 55 files. Bootstrap and export
of the intended 1.2.0.8 input matched 57 files. Comparisons exclude
ConfigDumpInfo.xml. Tree hashes are SHA-256 over Python
`json.dumps(relative_path_to_sha256, sort_keys=True).encode()` using
forward slashes. The update has no independent native oracle.

After successful installation the runner checks registry identity, exports,
and data through fresh COM sessions. It seeds catalog, document and register
rows, applies the XML update, checks old references and new field values,
then applies again and compares registration, payload and data IDs.

## Observed result

Source d6e96a548d105c3d3cb88ea60a3083e9bcc784f4, SQL Server 17.0.1165.4.
See [per-route evidence](covcombined-sql-first-install.json) for binary
and input hashes, command exits and cleanup. Exit 1. No first installation
succeeded. Activation, data writes, update and repeat remain untested pending #840.

| Build | XML import | CFE load |
| --- | --- | --- |
| 8.3.27.2214 | blocked, no matching cluster | blocked, no registry entry before cluster access |
| 8.5.1.1150 | extension not found | staging profile rejected |
| 8.5.1.1529 | write profile rejected | no registry entry |

Only client components were available for 2214. No other build was substituted.
The two 8.5 builds used separate private clusters for each route.
