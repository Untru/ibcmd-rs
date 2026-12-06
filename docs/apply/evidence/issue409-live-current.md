# SQL Server 17.0.1155.3 and 1C 8.3.27.2342 live checkpoint

## Native storage and backup probes

The Windows x64 platform's native `ibcmd infobase create` created a disposable SQL Server database with 72 tables. `SERVERPROPERTY('ProductVersion')` returned `17.0.1155.3`. A private agent from the 8.3.27.2342 installation started its own cluster and `rac infobase create` registered the disposable database on that cluster.

The probe selected `IBVersion, PlatformVersionReq` from `dbo.IBVersion`, then joined `sys.tables` and `sys.columns` for `Config`, `ConfigCAS`, `ConfigCASSave`, `ConfigSave`, and `Params`, ordered by table name and column ordinal. The result was `7|80313` and 35 column rows matching the five-table contract. SHA-256 over the canonical `IBVersion` and `COLUMN` lines with final LF was `49ab07a8ddb8c87ae1bdc47b1b5342dc2341dbf99cc777ede57ad8ec539bc0a3`.

SQL Server wrote a native full backup with `CHECKSUM, COMPRESSION`. `INSERT #LiveHeader EXEC('RESTORE HEADERONLY ... WITH CHECKSUM')` accepted the existing 59-column checkpoint table declaration and returned one row. The row had the disposable database's name, `BackupType=1`, `HasBackupChecksums=1`, and `SoftwareVersionMajor/Minor/Build=17/0/1155`.

A second probe used a native `BACKUP LOG ... WITH CHECKSUM, COMPRESSION`. The same 59-column table returned one checksummed type-2 row, including the database, family and fork identifiers and the first and last log sequence numbers.

The base commit `c948ca97` rejected a checkpoint unless the claimed platform was 8.3.27.2214, and its SQL preflight checked for 17.0.1135.8. This baseline is based on source inspection. The candidate's dry run against a native whole-XML `WSReference` change reached stage validation and refused the stage because it lacked the required root row. The runtime below uses the supported staged CommonModule body route.

## Legacy checkpoint and explicit continuation

The same Windows x64 candidate binary was used throughout both runs (SHA-256 `bcafc7518ef841240aaedca57ade7852ceabc039ddeb01e53f97ed199969045f`). Native import, apply and export established the CommonModule baseline. The candidate staged a body-only update through `mssql-stage-source-objects --file`, which wrote four rows (475 bytes) alongside eight active rows. The dry run verified the exact profile, returned `executed=false`, and left the stage available.

| Runtime check | Result |
| --- | --- |
| Direct LIVE with two sleeping SQL target handles and a real 1CV8C RAS session | Refused before publication. The direct RAS summary establishes logical registration and does not exempt SQL handles. |
| Direct LIVE after separately draining the two idle handles of the isolated 1C worker | Exit 0 in 2.162 s, with `continuation_required`. RAS still listed the original 1CV8C session. Native `HEADERONLY` showed exactly one token-bound cycle. |
| Explicit continuation with the 1CV8C RAS session still listed | Exit 1 at the session inventory gate. The one-set native header was identical to the phase-1 observation. |
| Explicit continuation after closing the owned client and its exact RAS session | Both inventories were empty. Exit 0 in 1.931 s, `complete`, `cycle_2_executed=true`. |
| Repeated explicit continuation | Exit 0, `already_complete`, `cycle_2_executed=false`. The two native header rows were identical to the preceding observation. |

Both log sets had checksums and the force-offline flag, matching database, family and fork identifiers, and the same database-backup LSN. Cycle 1 ended at LSN `46000000140000001`, the first LSN of cycle 2. The database ended `ONLINE/MULTI_USER/FULL` with eight Config rows and zero ConfigSave rows, and neither Config nor Params had a dynamic marker or alias. Native re-export returned 0 and the changed BSL matched the staged input byte for byte (SHA-256 `3b9182a5de67840b5ee44fe7341580465bbc0df364d606a4aefed29e48ae973b`).

The thin client displayed a `POST /e1cib/logForm` error during this run. Its output log was empty. The SQL handle drain and phase 1 ran consecutively, so the specific interruption responsible for the error was undetermined.

## Format-2 compact checkpoint

A separate disposable database and registration used a restored copy of the preceding baseline. With both inventories empty, `--live-compact-recovery` published a new four-row CommonModule body update (476 bytes) and completed both cycles. A new process read the format-2 envelope and adjacent recovery manifest and pack, then returned `already_complete`. Native `HEADERONLY` showed exactly two token-bound sets for the second database and a contiguous LSN chain at `46000000232000001`.

A same-length one-byte change to the recorded Config body caused a new continuation invocation to exit 1 with SQL error 57266, `live continuation published generation/rows changed`. The native header rows remained identical. Restoring the exact snapshot body restored the `already_complete` result.

A one-byte change to a copy of the compact recovery sidecar was refused at the digest check before SQL or RAC could run. The untouched package remained valid. Native re-export of the recovered database returned 0 and matched the staged BSL byte for byte (SHA-256 `8113128049cef4a9622e2d3f4d3dd77805b549836dcf74c1af2cbc64e317e021`).

The candidate refused general staged `--mode live` for 8.3.27.2342 before any write because `mssql.main.write` is undeclared. For the internal undo engine check, the existing SQL predicate, bound to the second database's actual identity, refused this build with SQL error 57561. The complete ordered physical headers and body digests of the five guarded tables were unchanged before and after the probe (SHA-256 `57b5a8cb833909aebd9c285f9328db843b413c050090c3c3374ae4f6435eda0c`). This exercised the existing SQL predicate only. The internal mutation path requires a creator-issued cold lifetime capability and still has its older exact-engine contract.

## Acceptance boundary

F-5 has a measured two-cycle recovery path after the operator closes the owned RAS session. F-17 has measured readiness refusal with a real session present and admission with both inventories empty. Neither result establishes warm cohort readiness, client code refresh or zero-error switching. The format-2 runtime and drift control address compact continuation under F-8. Generic guarded undo remains internal, and no operator command exercised it on this pair.
