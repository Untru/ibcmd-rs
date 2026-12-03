# Issue #344 integration checks on 8.3.27.2342

Windows release build from local merge `a569158872b1cff3ed3c4ac4a87f73506a3b681b`
of #344 evidence `40b18c1b3` and [PR #834](https://github.com/Untru/ibcmd-rs/pull/834)
at `be1a3f12d`. The executable SHA-256 was
`26186d8da807668f77d97bff83373409d88a74948f21f09070e5d8cb1aef6deb`.
Only disposable infobases were used for the successful mode checks.

## ONLINE

Native 8.3.27.2342 loaded the synthetic CF used in the
[previous ONLINE experiment](https://github.com/ShapaPro/ibcmd-rs/blob/be1a3f12db5630d9817c592afdc56efecf0cc320/docs/apply/evidence/issue409-online-current.md) and staged the same
CommonModule BSL edit with native partial file import. On SQL Server
16.0.1220.3, the public `infobase config apply --platform=8.3.27 --force
--dynamic=force` command exited 0. `ConfigSave` went from five parts to zero,
`Config` gained three dynamic aliases, and both `DynamicallyUpdated` records
were present. The same SQL connection reported SPID 69 before and after the
command. A native export returned the requested BSL byte for byte, SHA-256
`26cbac27566bc54b32bc24412a0935abd46236c3d1c0ccf2252a94217afe40cb`.

The drop-in command with the exact `--platform=8.3.27.2342` selector refused
before publication because that profile does not declare
`mssql.config.apply.dynamic`. On other disposable copies initialized from XML,
the release-level selector refused when `versions` changed unstaged metadata.
Those copies retained their stage. The successful control used the native CF
baseline and verified the storage as well as the command exit code.

## LIVE

The public staged-main command ran on SQL Server 17.0.1155.3 with a fresh
loopback RAS registration on 8.3.27.2342 and a disposable copy of the native
stage. After an ordinary checksummed full backup and a checksummed log backup,
`mssql-activate-staged-main --mode live --live-checkpoint --live-compact-recovery`
reported `complete`, `cycle_2_executed=true` and 1180 ms of idle readiness
checks. A separate `mssql-live-continue` invocation reported
`already_complete`, `cycle_2_executed=false`.

SQL history confirmed exactly two named sets for the tail file, each on the
same recovery fork, checksummed and marked force-offline. Cycle 1 ended at
LSN `44000000796800001`, where cycle 2 began. The database finished
`ONLINE/MULTI_USER/FULL` with nine active parts and no staged parts. A native
export returned the same BSL SHA-256 as the ONLINE control.

The old compact artifact created on SQL Server 16.0.1000.6 was refused by the
current 16.0.1220.3 instance with 57261. Native backup-header and SQL-state
readback matched before and after refusal. Warm readiness is outside the idle
SQL Server 17 control.

## Managed WORKER

The public managed-worker activation used 8.3.27.2342 and a disposable
database on the dedicated loopback SQL Server 16.0.1220.3 instance. The
controller verified all 15 active and staged physical headers and body hashes
against the previously measured fixture before allowing the run.

Run the tested release binary from an elevated Windows session against a
disposable, marker-free copy of that 11-active/4-staged fixture. Use a fresh
managed parent directory, unoccupied ports, and test-only SQL and infobase
credentials supplied through process environment variables. The SQL trust
option below applies to the dedicated loopback test instance.

```powershell
& $ibcmdRs mssql-activate-staged-main --mode worker `
  --platform-profile platform-8.3.27.2342 --allow-non-lab --sqlcmd-trust-cert `
  --server 'tcp:127.0.0.1,14409' --database $disposableDatabase `
  --sql-user $sqlUser --sql-pwd-env IBCMD409_SQL_PWD `
  --managed-worker-parent $freshParent --managed-platform-bin $platform2342Bin `
  --managed-powershell $windowsPowerShell `
  --managed-agent-port 23940 --managed-cluster-port 23941 --managed-ras-port 23945 `
  --managed-worker-first 23960 --managed-worker-last 23991 `
  --managed-timeout-seconds 120 --managed-startup-timeout-seconds 900 `
  --managed-registration-user $registrationUser --managed-registration-pwd-env IBCMD409_REGISTRATION_PWD `
  --managed-infobase-user $infobaseUser --managed-infobase-pwd-env IBCMD409_IB_PWD `
  --managed-observe-thin-client
```

The test controller waits for `observer-ready.json`, binds its nonce, target,
private endpoints and CLI PID, and starts one thin client built with the same
8.3.27.2342 platform. It supplies the announced poll path via `/C` and starts
the fixture's built-in observer. Once `observer-complete.json` matches the
original nonce, CLI PID and client PID, the controller sends a close request
to that client's window and waits for both the client and CLI to exit. It
then checks the full SQL postimage and the private listener inventory. See the
[pinned WORKER protocol and fixture evidence](https://github.com/ShapaPro/ibcmd-rs/blob/be1a3f12db5630d9817c592afdc56efecf0cc320/docs/apply/evidence/issue409-worker-current.md).

The CLI returned 0 and reported `handoff_proved=true`,
`publication=Committed`. The controller retained the original thin client and
verified the same RAC session after replacing its worker. It recorded three
additional polls, then requested and observed the client's graceful exit.
The CLI recorded `cold_shutdown_confirmed` and `protected_network_closed`.
An independent TCP census found zero listeners in the dedicated port range.

The SQL readback verified all four promoted physical rows and ended at 11
active parts and zero staged parts. Only the expected form module and
`versions` payloads changed. This run establishes the witnessed handoff and
shutdown path for the exact build and fixture. The case where a helper starts
between final Job enumeration and the agent signal remains open.

## Loaded ONLINE on BSP demo 3.1.7.343

The supplier's demo DT was restored to a disposable database. Native support
was removed on a lab copy to allow changing the observable CommonModule
return value. Two test databases shared a backup of that normalized copy.
Only the existing marker property changed, from `Telegram` to `IbcmdLab2`.

With three existing thin clients performing real invoice posting and report
generation, native ONLINE returned 0 in 19.17 s. The three journals recorded
78 confirmed posted-document/report pairs, including 55 completions within
the publication window. SQL readback matched the document IDs, comments and
posted flags. All three existing clients retained the original client and
server marker. A fourth simultaneous client hit the developer-license limit.
After the original cohort ended, a fresh client reported the new marker on
both sides and produced one matching posted-document/report pair.

The OWN command exited 1 in 1.73 s with unreadable legacy metadata layouts
(`Subsystem` record 21 and `Configuration` properties tuple 62 with 55
fields, among the reported reasons). The old cohort still returned 12
posted-document/report pairs, all confirmed in SQL. OWN loaded publication on
this corpus remains open.

## Loaded ONLINE on BSP demo 3.1.11.309

Two disposable SQL Server 17.0.1155.3 databases were restored from one
checksummed copy of the demo DT after native support removal and ordinary
apply. Each had 9825 active parts and five native-staged parts. The same
one-literal CommonModule change and the same three-client workload were used.

| ONLINE command | Wall time | Confirmed pairs in the existing cohort | Completions inside the command window | Client median / p95 |
| --- | ---: | ---: | ---: | ---: |
| Native `ibcmd` 8.3.27.2342 | 7428 ms | 44 | 23 | 135 / 616 ms |
| `ibcmd-rs` release `a56915887`, profile `8.3.27` | 3341 ms | 29 | 9 | 138 / 813 ms |

Both commands exited 0, cleared the stage and added three dynamic aliases.
All old clients continued to report `Telegram` in client and server calls
after publication. After stopping each old cohort, a fresh client reported
`IbcmdLab2` on both sides and returned two successful posting/report pairs per
database. All 77 returned document IDs matched posted SQL rows and the exact
test comments. No unreturned test commits or observer errors were found.
Native selective exports of both published modules matched the proposed
BSL at SHA-256 `c1cd1fac42458cb11856157bf109cf0ab9ae70a66c05e47308f36316c8fda1b3`.
The fourth client was kept out of the three-seat developer license window.
These are measurements of one publication per twin, with a bounded cohort.

## LIVE with the BSP 3.1.11.309 workload

A third twin remained on SQL Server 17.0.1155.3 with five staged parts and a
primed full-recovery log chain. During real work by three thin clients,
the public compact LIVE command refused before publication because its RAS
summary could not exempt the SQL sessions. The ordered active and staged
row-name, part, length and body-hash snapshots matched before and after the
refusal. The cohort returned 15 posted-document/report pairs, all confirmed
in SQL. No recovery manifest was produced on refusal.

After the three owned sessions closed, LIVE completed both cycles on the
same stage and reported 1229 ms for the idle readiness check. The replay
returned `already_complete`. The checksummed log sets were contiguous at
LSN `63000001704000001` on the same recovery fork. The database finished
`ONLINE/MULTI_USER/FULL` at 9825 active parts and zero staged parts. Native
source readback matched the ONLINE marker module byte for byte. One fresh
client reported `IbcmdLab2` on both sides and returned two verified
posting/report pairs. Warm switching with connected users remains open.
