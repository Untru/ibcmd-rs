# MSSQL without native ibcmd: first apply is not implemented completely

Measured on 2026-12-01 using the published Windows x64 v0.7.0 binary,
source `babf7c6a0d720a6daff2d1c4721040f5acdb504c`, binary SHA-256
`114dba8651455e1ae69f15276b66fd6922c6a8cc3d206812adaef6b181469ed5`.
This is a **failing baseline**, not acceptance of a new own apply.

## Environment and input

- Local SQL Server 2025, Windows integrated authentication.
- A new disposable empty SQL database, with both physical files in the
  dedicated laboratory directory. Physical database provisioning/inspection
  used a .NET SQL client; every configuration operation below used ibcmd-rs.
- Candidate `PATH` was empty; `IBCMD_*`, `V8*`, `ONEC*`, `JAVA_*`, `JDK_*`
  and `EDT_*` discovery/settings variables were removed.
- Explicit declared profile `8.5.1.1150`. This selects stored format rules;
  it is not a claim that a platform process of that build participated.
- Explicit `--trust-server-certificate` for the local test SQL certificate.
  No SQL Server or OS certificate settings were changed. An earlier attempt
  without that option correctly refused the untrusted certificate and was
  retained separately; it is not counted as an apply failure.
- Source: repository-owned synthetic
  `tests/fixtures/file-infobase/tiny-source`, XCF 2.21, one common module.
  No typical-configuration code, private CF or database is used as a fixture.

## Commands and results

After provisioning the empty SQL database, run with an absolute path to the
published `ibcmd-rs` binary and the same connection/profile parameters:

```text
ibcmd-rs infobase create --dbms=MSSQLServer --db-server=<server> --db-name=<disposable-db> --platform=8.5.1.1150 --trust-server-certificate
ibcmd-rs infobase config import --dbms=MSSQLServer --db-server=<server> --db-name=<disposable-db> --platform=8.5.1.1150 --trust-server-certificate <repo>/tests/fixtures/file-infobase/tiny-source
ibcmd-rs infobase config apply --dbms=MSSQLServer --db-server=<server> --db-name=<disposable-db> --platform=8.5.1.1150 --trust-server-certificate --dynamic=disable
ibcmd-rs infobase config export --dbms=MSSQLServer --db-server=<server> --db-name=<disposable-db> --platform=8.5.1.1150 --trust-server-certificate <fresh-output>
```

| Operation | Result | Elapsed |
|---|---|---:|
| Own create: initialize existing empty SQL database | exit 0 | 3.998 s |
| Own XML import | exit 0 | 0.899 s |
| Own first apply | exit -1 (Windows unsigned status 4294967295) | 0.455 s |
| Own export after the refused apply | exit 0 | 0.292 s |

Apply stderr:

```text
[ERROR] Config holds no versions row
[ERROR] Обновление конфигурации базы данных завершено с ошибкой
```

Direct read-only inspection after the refused apply:

| Table | Rows |
|---|---:|
| Config | 0 |
| ConfigSave | 7 |
| DBSchema | 1 |
| SchemaStorage | 1 |

The successful export is therefore not proof of a successfully applied
configuration: the stage remains and no active Config generation exists.
No native ibcmd was run to complete the failed operation. The exact disposable
database was dropped after verifying that both physical file paths belonged
to the laboratory directory; provisioning, command and cleanup receipts are
retained privately.

## Required correction

Issue #817 must cover first-generation planning from a genuinely empty
Config, not only changes against an already initialized `versions` row.
Implement the corresponding service state and schema initialization through
the same verified publication as configuration promotion, then prove this
case, subsequent changes, repeat and data preservation without a native
fallback. Merely treating missing versions as an empty string or moving
seven ConfigSave rows is not a validated initialization algorithm.
