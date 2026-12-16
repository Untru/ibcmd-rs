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
