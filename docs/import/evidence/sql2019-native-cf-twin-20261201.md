# SQL Server 2019: direct product import with a native CF reference

This measurement covers #572 on SQL Server Developer **15.0.2210.4** and native
1C **8.3.27.2214**. Both the empty-target and existing-target product imports
completed, passed whole-tree verification, and were accepted by native apply and
export. The reference route is explicitly **native XML → CF → SQL load**.
It is not a successful direct native XML → SQL measurement.

The measured source is `b9c12e36786b69b70f4dde40922d719ef33c409b`, product version
`0.7.0`, default features disabled, built with `cargo build --locked --profile iter`.
Frozen executable SHA-256:
`44ef03a3f2d1672a2e4bd477ca5167bcbeb25678ea32fe794083b80fbb306e37`.
The binary has no embedded Git revision. The clean checkout, build log, frozen
hash and complete compile-input Git-object inventory bind the measurement.
The [companion record](sql2019-native-cf-twin-20261201.json) retains that measured
identity. A later evidence/history-only commit must show no difference in those
compiled inputs; it must not claim that this executable was rebuilt at that
later revision.

Native executable SHA-256:
`11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b`.
All targets were newly created disposable databases, with physical files and
database GUIDs checked before and after the run. No original infobase, server
permission or security setting was changed. SQL passwords were passed through
the child environment or native `--request-db-pwd` stdin, never argv or logs.

## Native reference and complete input custody

The original public input is
`tests/fixtures/external/home_page/two_variable/input.cf`, SHA-256
`f2a236f7babbc194655e903e24f7686d25dc368ec6c4d0dd61af047b8db8b86a`.
Native loaded/applied it and exported the complete 11-file tree. The existing
target control appends one English comment to a public form module; its complete
module grows from 187 to 239 bytes. All other source bytes stay unchanged.

Retained direct-native-SQL/XML controls returned incomplete trees, or retained
the unedited module, despite successful command exits. Separate single-database
controls sometimes passed. Neither inherited/forced locale, omitted export
manifest, nor explicit classic apply established a universal explanation.
Those failures remain failures, with cause undetermined, and are not counted as
acceptance or successful timings. The complete source/reference gate stops them
before the corresponding product import.

The successful reference uses these documented native commands in new owned
file/database contexts. Connection and path placeholders below are disposable;
each native command has a separate work directory.

```text
ibcmd infobase --db-path=<NEW_FILE_CONTEXT> --data=<NEW_CREATE_DATA> create \
  --locale=ru_RU --load=<PUBLIC_INPUT_CF> --apply --force
ibcmd infobase --db-path=<NEW_FILE_CONTEXT> --data=<NEW_IMPORT_DATA> config import \
  --out=<NEW_NATIVE_CF> <NATIVE_CONTENT_XML>
ibcmd infobase --db-path=<NEW_FILE_CONTEXT> --data=<NEW_FILE_EXPORT_DATA> config export \
  --file=<NEW_NATIVE_CF> <NEW_CF_EXPORT>
ibcmd infobase <REFERENCE_SQL_CONNECTION> --data=<NEW_SQL_LOAD_DATA> \
  --request-db-pwd config load --force <NEW_NATIVE_CF>
ibcmd infobase <REFERENCE_SQL_CONNECTION> --data=<NEW_SQL_APPLY_DATA> \
  --request-db-pwd config apply --force --dynamic=disable
ibcmd infobase <REFERENCE_SQL_CONNECTION> --data=<NEW_SQL_EXPORT_DATA> \
  --request-db-pwd config export <NEW_SQL_EXPORT>
```

Native receives an independently checked copy of all **ten content files**,
omitting only the root export version manifest `ConfigDumpInfo.xml`. The original
11-file tree remains unchanged and is what the product imports. Input receipts
bind every original/copied file and the generated native CF hash. Both the native
CF export and native SQL export must match the original complete **11-file** tree
before the product is allowed to run. This input distinction is recorded rather
than hidden through output normalization. No output file is excluded.

## Product route and measured result

For each route, `IBCMD_RS_STAGE_VERIFY=1` and `IBCMD_RS_STAGE_TIMING=1` were set;
the password was supplied separately through `IBCMD_DB_PSW`.

```text
ibcmd-rs infobase config import --dbms=MSSQLServer \
  --db-server=<TEST_SERVER> --db-name=<PRODUCT_TARGET> --db-user=<TEST_LOGIN> \
  --source-version=2.20 --trust-server-certificate --report=<REPORT> <XML_ELEVEN>
ibcmd infobase <PRODUCT_SQL_CONNECTION> --data=<NEW_PRODUCT_APPLY_DATA> \
  --request-db-pwd config apply --force --dynamic=disable
ibcmd infobase <PRODUCT_SQL_CONNECTION> --data=<NEW_PRODUCT_EXPORT_DATA> \
  --request-db-pwd config export <NEW_PRODUCT_EXPORT>
```

The explicit certificate trust applies only to this encrypted local test
connection with a self-signed certificate. The default connection first refused
that certificate, with complete physical Config/ConfigSave/Params snapshots
unchanged. There was no automatic downgrade or external-tools fallback.

| Complete cycle | Product import, s | Native apply, s | Native export, s | Sum of these command durations, s |
| --- | ---: | ---: | ---: | ---: |
| Empty target | 0.839349 | 16.264233 | 14.406536 | 31.510118 |
| Existing target, changed module | 0.366214 | 8.907439 | 8.173998 | 17.447651 |

Import includes admission, preparation, snapshot, verification, transport and
atomic publication. The independently measured import-to-apply intervals were
17.758169 s and 9.851240 s, including the staged-state probe. The last table
column is a sum of separately measured command durations, not an independent
end-to-end wall interval. These small clean-room timings do not measure ERP
latency or peak memory, and do not compare equivalent reference import costs.

Both product verifications checked all **ten content files**, with ten identical
and eleven state rows. Every complete native SQL comparison has **11 files,
10 byte-identical, no missing or extra files**. In `ConfigDumpInfo.xml`, only
eight `Metadata.configVersion` values differ. Every element, text, tail, other
attribute, identifier and entry order matches. Raw inventories are compared
before classification. A repeated classic native apply reported no update
required after each successful cycle.

Malformed extra XML and an unlisted module were independently refused; the latter
reached the full-tree ConfigSave comparison. Each control preserved all seven
physical header/payload fields of every row in Config, ConfigSave and Params,
including full binary length and SHA-256. Historical live SQL mutation/rollback
tests remain separately attributed to their recorded source and executable in
[the earlier evidence](sql2019-2214-20261201.md); they are not described as newly
executed by this native protocol.

This records classic import acceptance, not dynamic/LIVE/WORKER or native
8.3.27.1859 OWN apply. SQL Server 2019 (15.x)+ is the supported minimum; SQL2012
support is not established. Local full CI, relevant hosted checks and independent
review of the exact final candidate remain separate merge requirements.
