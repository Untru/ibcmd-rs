# Compact LIVE on 8.3.27.2342 and SQL Server 16.0.1000.6

The test ran on Windows x64 on 2026-12-02. The 1C tools used build
8.3.27.2342. The dedicated loopback IBCMD409 instance reported SQL Server
16.0.1000.6. Its certificate required the explicit lab trust option. The
product reads the native layout and the exact RAS registration before
publication. The public direct route uses the RAS summary and leaves
`physical_database_binding_verified=false`.

A disposable SQL database established the backup metadata contract. Native
full and log backups used `CHECKSUM, COMPRESSION`. Both
`RESTORE HEADERONLY ... WITH CHECKSUM` results inserted into the renderer's
59-column table. The rows reported types 1 and 2, checksums enabled, and
software version 16/0/1000.

## Connected client control

Native import and ordinary apply established the built-in observer at
sentinel 1 in a separate registered database. A selected CommonForm module
change staged the sentinel-2 body plus the three service rows. There were
nine active rows, four staged rows and no dynamic markers or aliases.

The direct public compact LIVE command exited 1 before publication while
the original thin client was polling. The error identified actual SQL
target sessions that the logical RAS summary could not exempt. All
ordered Config and ConfigSave headers and body hashes were unchanged. No
tail or recovery artifact was created. Original client PID 26312 and RAS
session `5767901d-0248-4470-bc7a-bd778e6a985d` remained present and kept
reporting sentinel 1. This was an active observer of the old configuration.

## Restored fork and idle compact completion

An idle restored copy exposed a recovery precondition. A normal full
backup had completed on the new fork. The first tail still started on the
parent fork. The original continuation retained the committed cycle 1 and
refused error 57263 because `FirstRecoveryForkID` differed from
`RecoveryForkID`. The tail and compact package were preserved.

A separate idle restored copy reproduced the unprimed state. Its
`last_log_backup_lsn` equaled `fork_point_lsn`. The corrected product
command refused with 57271 before writing any artifact or changing the
physical Config/ConfigSave digest. A normal checksummed `BACKUP LOG` then
advanced the current fork's last backed-up LSN beyond that point. The
checkpoint guard verified the matching database/family/fork and log
position in SQL backup history.

The corrected Windows x64 candidate binary was
`EBA06706A6A4655656FD71047D2E90DE5867DF86A0A2CCB61686DBD8D1043A28`
(SHA-256). On the primed idle copy:

- The public compact command returned 0 in 2672 ms, with
  `state=complete` and `cycle_2_executed=true`.
- A new process read the format-2 package and returned 0 in 279 ms, with
  `state=already_complete` and `cycle_2_executed=false`.
- Native HEADERONLY showed exactly two type-2, checksummed, force-offline
  log sets on the current fork. Cycle 1's last LSN and cycle 2's first
  LSN both equaled `40000000381600001`. Both sets referred to database
  backup LSN `40000000334400001`.
- The database ended ONLINE/MULTI_USER/FULL. All four expected physical
  staged rows matched their published Config headers and body hashes.
  Config had nine rows, ConfigSave had zero, and neither dynamic marker
  nor alias remained. Native BSL re-export matched the input at SHA-256
  `F0ACDB6B29CC04309E3F3CD7A79955C18CEB3DC8669164E179663BEB18CBF283`.
- A changed copy of the compact recovery sidecar was refused at its
  digest check. A same-length one-byte change in an actual published
  body was refused with 57266. Restoring the original exact body restored
  the idempotent `already_complete` result.

A second primed idle copy used the timing candidate, SHA-256
`4BAFA07B2E8F3CB21AB49D3975D72D3E1842A6413ACEAC593AD1A0E3A73C5208`.
The command completed in 4393 ms and reported `readiness_check_ms=1172`
for both bounded idle observations before cycle 2.

The standalone continuation with built-in SQL certificate validation
exited 1 on the lab certificate with `UnknownIssuer`. The same artifact
and executable succeeded with explicit `--sqlcmd-trust-cert` and returned
`already_complete`. Native HEADERONLY still showed the same two log sets
and the physical state was unchanged. This control used candidate SHA-256
`C9B3319429E5E4627FCECF70330FCDE51ED4F03634C38CEF4E86FA7EBB8E922E`.

The warm client continued to report sentinel 1 on its own database
through the independent idle experiment. These measurements cover idle
compact continuation and a connected-client refusal. Same-session warm
switching, generic guarded undo, and artifact survival across power loss
remain open.

## One continuation across owner close

A separate restored SQL Server 16.0.1000.6 database and private 8.3.27.2342
cluster exercised the public checkpoint and continuation commands. The
database had a full and regular log backup on its current recovery fork.
The stage contained four rows for a CommonForm module change. The Windows
x64 CLI SHA-256 was
`726D53E29B3D06A31A8E30932539A5F56F847589F9C8D7F1BCF0468D782FEDF6`.

The test opened one owned COM client, PID 32736, with RAS session
`3c047f5a-18b5-4a59-b0c2-3a7814c9bf4e`. Before activation the harness
closed two sleeping SQL handles of its own private 1C worker after
checking that neither had an open transaction. The RAS session remained
present. Public compact activation committed cycle 1 and returned
`continuation_required`, with exactly one token-bound backup set.

One public `mssql-live-continue` invocation, PID 52616, reported that it
was waiting. At 7.453 seconds it still had the original RAS session and
the single backup set. The test owner then instructed its COM client
to close normally. The RAS session disappeared without an administrative
terminate command. The same continuation process returned
`state=complete`, `cycle_2_executed=true` and `readiness_check_ms=9646`.
A fresh invocation returned `already_complete` with
`cycle_2_executed=false` and left the two backup sets unchanged.

An independent native `RESTORE HEADERONLY ... WITH CHECKSUM` confirmed
two checksummed, force-offline type-2 sets on the same recovery fork and
a contiguous LSN boundary at `41000000288800001`. The database was
`ONLINE/MULTI_USER/FULL` with 11 Config rows, no staged rows, and no
dynamic marker or alias. The private Job fell from nine active processes
to zero, leaving no selected listeners. All 200 dynamic WFP filters closed.

The receipts are under
`C:/oc-work/issue409-f12/11ae8e36-b068-44c8-9ce1-c84153c90fcc`.
This establishes a resumable checkpoint while the operator's client
closes. The activation stage was SQL-idle. Active SQL work at commit and
a switch that preserves warm client execution remain unclaimed.
