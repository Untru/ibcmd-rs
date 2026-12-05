# Issue #409 on 1C 8.3.27.2342 and SQL Server 17.0.1155.3

## Native authentication control, 1 December 2026

A fresh private console cluster used an empty registry under
`C:/oc-work/issue409-worker-current`, control ports 18440, 18441 and 18445,
and worker range 18460–18463. The test spawned its own `ragent.exe` and
`ras.exe`, checked the private listeners, and required the native agent
version response and exactly one cluster before running RAC writes. No
infobase was registered during the authentication control. The separate
PowerShell/Python control did not invoke the Rust managed creator.

| Tool | File version | SHA-256 |
| --- | --- | --- |
| `ragent.exe` | 8.3.27.2342 | `4727f6fbcd34d7b7642eaf1dd28d122ead518d862b193f1ce675f406df55c590` |
| `ras.exe` | 8.3.27.2342 | `319e0c46a0c67187998fe02105a86408ff4241c791d36c9d9bc5db223021e5d5` |
| `rac.exe` | 8.3.27.2342 | `ee7288366464f80db42e01a3688240485f04725be82f8a026fa9e735e8d731c8` |

Each administration family started with exactly one generated password-only
administrator. The correct-credential control registered and removed a
generated additional administrator (both native commands returned zero).
Authenticated readback found exactly the additional record after registration
and the complete original record after removal. Each negative attempt used a
distinct generated name. Authenticated readback confirmed that every field of
the original record was unchanged, with zero new records in all four cases.

| Family | Registration credentials | Exit (signed) | Stdout bytes | Stderr bytes | Stderr SHA-256 |
| --- | --- | ---: | ---: | ---: | --- |
| Agent | Wrong password | −1 | 0 | 83 | `ff4def87d95357deb3c3932a6754976de8abdeaddb8324ed7f54d76aa1401705` |
| Agent | Implicit OS | −1 | 0 | 106 | `ce06cef451324dd69e2563a5a1e87cc13b5adbe8da5406e730fdbe45736e309b` |
| Cluster | Wrong password | −1 | 0 | 83 | `ff4def87d95357deb3c3932a6754976de8abdeaddb8324ed7f54d76aa1401705` |
| Cluster | Implicit OS | −1 | 0 | 83 | `ff4def87d95357deb3c3932a6754976de8abdeaddb8324ed7f54d76aa1401705` |

The first worker PID (45856) already owned a listener in the private worker
range at 20:17:29 UTC, before the first administrator was registered. The
production creator refuses a worker present before its authentication barrier.
The [8.3.27 Administrator Guide](https://1c-dn.com/library/tutorials/1c_enterprise_administrator_guide_client_server_mode_8_3_27/)
describes this default-cluster startup when the registry has no cluster list.
The native authentication result therefore supplies denial evidence for this
build and environment while leaving managed worker admission unproved. The
laboratory teardown confirmed no remaining owned process or private listener.
The sanitized receipts are in
`C:/oc-work/issue409-worker-current/native-auth.jsonl`.

A second native run on 2 December used an exclusive Windows Job and scoped
Windows Filtering Platform filters established before process creation. All
four refused registrations returned −1 with empty stdout. The wrong-password
attempts and cluster implicit OS attempt returned 44 stderr bytes (SHA-256
`6a7838cbfaf0a818f66895a5d9d9efbe9b5446a4d9eb130a181d04eb84714030`).
Agent implicit OS returned 56 bytes
(`58a3ef613c80182b2e468c76b9ebe6b7e17480c794c36f53eb003755780637b6`).
Authenticated readback found the original inventory after each refusal.
The early worker had PID 40268. At teardown the Job's active count fell
from eight to zero and the private listener inventory was empty. These
are native controls for the same three pinned executables. The run did
not perform a staged switch through the public Rust CLI. Receipts:
`C:/oc-work/issue409-wfp/974eb6cd-21a2-4fc9-ae27-bf6adb116fac/{auth,teardown}.jsonl`.

The installed 8.3.27.2214 client lacked the server and administration
components. On the public managed CLI, selecting the 2214 profile without a
SQL user returned exit 1 with `fresh managed worker requires explicit
--sql-user`. The unique creator parent stayed empty and none of the 35
selected ports gained a listener. This checks the public credential gate;
no 2214 server process started.

## Database control

Native `ibcmd.exe` 8.3.27.2342 created a disposable `ibcmd_rs_409_worker_2342`
database on SQL Server 17.0.1155.3 and loaded, applied, and exported
`tests/fixtures/external/search_form/input.cf`. All four native commands
returned zero. After apply, `Config` held eight rows and `ConfigSave` held zero.
SQL Server placed the private database files on C: under its default data path.
The SQL preflight used Windows integrated authentication. ODBC 18 rejected the
instance certificate under CA validation. The explicit local test connection
used `sqlcmd -C` and reported `encrypt_option = TRUE`. The test made no
service or machine trust-store change. The instance is Windows-authentication
only (`IsIntegratedSecurityOnly = 1`); the public managed creator currently
requires an explicit SQL login/password.

A native XML import of the same fixture with a comment appended to the form
module returned zero and left eight `Config` rows and six `ConfigSave` rows.

## Public managed WORKER refusal

The measured `ibcmd-rs.exe` SHA-256 was
`bcafc7518ef841240aaedca57ade7852ceabc039ddeb01e53f97ed199969045f`.
Both `mssql-activate-staged-main` and `mssql-apply-source-change`, with the
complete managed argument group and `platform-8.3.27.2342`, returned exit 1
with `fresh managed worker requires platform-8.3.27.2214 and --mode worker`.
The supplied password environment slots were unset. The observed refusal
preceded credential lookup. The private parent remained empty and none of the
configured ports listened afterward. Before and after receipts over the two
tables match at SHA-256
`e4a5ce2227b5b243b310ec4f065610568c0cdb172fa8e87c78027161ca01444b`.
The receipts include each filename, part number, creation/modification,
attributes, declared data size, and SHA-256 of the row body. This establishes
the pre-effect refusal on the staged fixture.

## Native worker control setup

The first worker-control startup stopped before the first RAC call because a
private-range listener was missing from an incomplete process census. The
second observed the same listener repeatedly and declined to authorize a RAC
write. An independent census identified the owner as `dbda.exe` from the exact
2342 bin, direct child of the test's `ragent.exe`, with `--data` under the
private registry and TCP ports 18462 and 18463. Its reported version was
`1.3-21`, SHA-256
`5df875593829b6f674cdb0b6042c537fa3588f78f7b6dac695560ed025d9e267`.
Both private attempts ended with no remaining listeners. The next fresh run
includes the pinned-path `dbda.exe` identity in both process censuses. This
matches its role as a private descendant and does not treat the helper as the
worker targeted by RAC. The Rust creator already includes `dbda.exe` in its
native executable inventory.

On the next private lifetime, native RAC registered exactly one existing SQL
database with integrated authentication. A native thin client loaded it and
reported fresh server polls from 1C session number 1. The session inventory
reported nil `connection` and `process` UUIDs on an idle sample even while its
separate `1CV8C` connection rows identified the one worker and the test
infobase. Two private management connections (`AgentStandardCall`, `RAS`) had
nil infobase UUIDs. The initial strict attribution stopped before turn-off;
cleanup unregistered the sole infobase and proved private listener absence.

## Native switch with an existing thin client

In a separate fresh private registry, the 2342 thin client polled a built-in
form through a test observer once a second. The server-side form constructor
set the sentinel to 1 in the active configuration. Native import had staged
the constructor with sentinel 2. Before signalling, two process censuses and
the private listener bound RAC worker `f3fd58f5-71b4-4065-9ac2-01de19c013ce`
to owned PID 17768. The sole registration and all non-management connections
belonged to the test database.

| Observation | Result |
| --- | --- |
| Native `config apply --force --dynamic=force` with the client open | Exit 0 in 6.235 s. Client still reported sentinel 1 before the worker signal. |
| Authenticated `rac process turn-off` of that worker | Exit 0 in 0.281 s. |
| RAC connection handoff | Same thin client PID 47792 and session UUID `c6e99dd1-144e-4ace-96ff-f4a52f011607`; target connections appeared on private replacement UUID `8a5adccd-d9e6-4813-8213-da83356e2e53`, PID 53356. The replacement started about 62 s after RAC returned. |
| Existing client's sentinel after handoff | Unproved. The last application-level poll recorded sentinel 1 at 23:31:09 local time. The replacement started at 23:31:11. No later successful poll or poll error was recorded before cleanup. |
| SQL and native source readback | `Config=15`, `ConfigSave=0`, with the expected dynamic-generation rows. A new native XML export exited 0 and showed the active constructor with sentinel 2. |
| Cleanup | Test client stopped, sole registration removed, no private process or listener remained. |

The run produced `native-worker-r4.jsonl`, `client-polls-r4.log`,
`native-online-r4.log`, and `native-after-worker` under the private lab root.
This verifies the native turn-off and transport/session handoff on the measured
pair. Delivery of updated code to an already open client remains unproved.

## Repeat with a built-in observer

The one-off configuration used its own `ManagedApplicationModule.bsl` startup
handler and accepted the local journal path through `/C`. The thin client used
no `/Execute` argument or change to workstation security settings. A fresh
private registry again registered exactly the test database with Windows
authentication. Client PID 7156 and session UUID
`812ecb6b-68b2-405d-a7d4-4cc56eaf139c` initially read sentinel 1 once a second.

Native dynamic apply returned 0 in 6.120 s, and the fixture still reported
sentinel 1 before the signal. A new process inventory confirmed the same worker
UUID and PID 50172 between apply and turn-off. RAC turn-off returned 0 in
0.156 s. The replacement, PID 17012, started at 23:38:49 local time and received
target connections. The RAC inventory still carried the original session
UUID. The last application-level poll from the original client was sentinel 1
at 23:38:46; zero polls followed the confirmed handoff. The operator observed
the platform's fatal restart/terminate dialog on that client and stopped it.
The already-running test controller then launched its scheduled fresh client
PID 40708, which read sentinel 2 at 23:39:39 without external processing.

The controller was interrupted during teardown. The later OS check found no
test client, owned cluster process or listener on any test port. The private
registry was retained, so registration removal in this repeat remains
unproved. The separate first switch run completed its deregistration.
`native-worker-builtin.jsonl`, `client-polls-builtin.log` and
`client-fresh-builtin.log` hold the repeat receipts. The native transport
handoff and fresh-client visibility reproduced. The existing session lost
application-level responses and did not observe the new sentinel.

## Historical worker inventory handling

The implementation at the time inserted every `infobase` UUID into its loaded
set. Bringing up 2342 required explicit classification for the
observed nil-infobase `RAS` and `AgentStandardCall` management rows. The lab
control had one authenticated test registration, a stable process UUID bound
to the native executable and private listener, and exact management application
names with zero `conn-id` and `session-number`. The observed idle thin-client
session had a nil process UUID. Its separate nonnil infobase connection rows
established worker attribution. The creator at that revision admitted only
2214. The later 2342 result is recorded under Public WORKER acceptance below.

Windows authentication is available to the native registration command when
its database username/password switches are absent. The Rust creator still
requires explicit credentials. Fresh `ragent` startup automatically produces a
worker before both administration families are authenticated. An authenticated
empty registry snapshot proves current emptiness, while the production history
boundary requires authority over the period before this snapshot. No documented
worker-free startup or atomic cluster creation with its first administrator was
found for this build. Positive production startup would require a separately
proved history boundary before an initial worker can be signalled or replaced.

## Bounded client supervision

The lab runner now starts a watchdog after the first successful observer
heartbeat. If its private journal stops appending for ten seconds, the
watchdog terminates the original `Popen` child only. It never signals a PID
discovered in a census, opens no dialogs and does not launch a replacement
client. The revised runner was syntax-checked without opening another GUI.
Two headless controls verify that a stalled child exits while an unrelated
child survives, and that continued appends and normal watchdog shutdown
leave the observed child running. The reusable watchdog and its tests are in
`scripts/apply-lab/worker-observer`.

## Turn-off control without publishing any configuration

The host ran the existing sentinel-2 fixture on 8.3.27.2342, with one
registration on the private cluster and the original four-port worker range
18460–18463. The built-in observer ran the original thin client on a private
Windows desktop. Its process handle remained live throughout the test and
the watchdog did not expire.

RAC turned off worker PID 40896, UUID
`ee999ff7-d853-453c-ad99-a587c5d2d210`, at 2026-12-01 20:59:20 UTC. The
replacement PID 51160, UUID
`e8b248cb-1ad4-4b3d-9811-a99f52f09de8`, listened on the same TCP port 18460
about 61 seconds after turn-off. Thin client PID 45980 retained session UUID
`a199485b-08ad-4108-be3d-e13df9d87616`. Four successful server-side
sentinel-2 polls followed the confirmed replacement, with zero observer
errors. All four narrow-range TCP ports were allocated during the wait.
Cleanup removed the registration and left zero private listeners and
owned processes.

The receipts are `native-worker-ctl-none.jsonl` and
`client-polls-ctl-none.log` under the private lab root.

## Ordinary promotion with a 32-port worker range

A native offline import/apply reset the same fixture to sentinel 1. Native
import then staged the sentinel-2 XML without applying it. SQL readback
showed 9 active and 7 staged rows, with no dynamic-generation rows. The
private cluster on 8.3.27.2342 used worker ports 18460–18491. Its expiry
timeout was 60 seconds, lifetime limit 0, session fault tolerance 0, and
its restart schedule empty. The observer used the private Windows desktop,
without /Execute.

The lab SQL transaction mirrored the ordinary row transition of Worker:
replace Config rows by staged key, preserve all seven staged row fields,
and empty ConfigSave. Its fixture-specific guards required no dynamic
markers or aliases. This was the SQL transition and authenticated RAC
handoff on a single private registration; the public managed creator was
outside this control. The transaction exited 0 in 0.110 s, reporting
7 promoted and 9 active rows. The original client continued to report
sentinel 1 before the worker signal.

RAC turned off PID 47856
(`c3d134ed-2583-4253-823c-1969f9f8b154`) at 21:05:47.832 UTC on
2026-12-01. The old process listened on 18460. By 21:05:50.131 UTC the
replacement PID 36784
(`f5f519b3-f40d-49e3-93c9-7f79cc9bfca4`) listened on 18464 at the same
time. The old listener was gone at 21:05:55.783 UTC. This demonstrates
overlapping listener availability on the expanded range. The eight
worker/helper listeners recorded in the wide trial occupied only five
distinct worker ports across IPv4 and IPv6.

The original client PID 18756 and session UUID
`96c03512-2d7f-4897-aa0c-d6a0517fc7cb` stayed live. Sentinel 2 first
appeared at 21:05:54 UTC. Three more consecutive sentinel-2 polls followed
confirmed RAC/OS replacement attribution. No observer errors or watchdog
expiry occurred. The raw output is `native-worker-ctl-ordinary-wide-r2.jsonl`,
`client-polls-ctl-ordinary-wide-r2.log`, `transition-ctl-ordinary-wide-r2.jsonl`
and `native-online-ctl-ordinary-wide-r2.log` under the private lab root.

## Ordinary promotion with four worker ports

The same XML fixture was reset and staged again using the native import.
This stage included an additional part-zero `version` row whose body
equalled the active body. The guarded ordinary SQL transaction reported
eight promoted rows and nine active rows at exit 0. The original client
PID 16196 had session UUID `260ae928-0923-4a01-8842-50a98c15a2fc`.

RAC turned off PID 40108 (`ececcd1d-633b-4b56-8504-7f3a07d74a1b`) at
21:12:15.946 UTC. The other three worker-range ports remained allocated
to DbDA. The old worker's listener on 18460 vanished at 21:13:16.140 UTC.
The replacement PID 50564 (`8a3e0f2f-2b38-4f5d-882d-39d206ef8105`)
listened on 18460 by 21:13:18.545 UTC. These listeners did not overlap.
The original client recorded sentinel 2 from 21:13:20 UTC, approximately 64
seconds after turn-off. Three more consecutive sentinel-2 polls followed
confirmed RAC/OS replacement attribution. The original process handle
stayed live, and the observer recorded zero errors. The narrower range
delayed the worker and the marker without preventing either. The receipts
use the `ctl-ordinary-narrow` suffix under the private lab root.

## Native dynamic apply on the same 32-port range

The comparison reset the same fixture to sentinel 1 and staged the same
sentinel-2 XML. Native apply with `--dynamic=force` returned 0 in 6.234 s.
SQL showed 17 active rows, including seven `_dynupdate_` aliases, and
zero staged rows. The pre-signal client still returned sentinel 1.

RAC turned off PID 16936 (`5d4b5d54-e978-489a-ae84-e38b79dcd59c`) at
21:08:52 UTC. By 21:08:54.671 UTC, it still listened on 18460 while
replacement PID 50564 (`6feae56d-acb5-4ed4-b004-5050ce9baabb`) was
listening on 18464. RAC attributed the existing client PID 45584 and
session UUID `719ddd00-66de-40ae-8c73-965af45ca8f5` to the new worker.
The last poll was at 21:09:35 UTC. All 25 polls after confirmed handoff
read sentinel 1. The client stayed responsive, including on the private
desktop, and its watchdog did not expire. This comparison therefore
passed application continuity and failed adoption of the new marker.

The wide range enabled the same early overlapping worker startup in each
publication mode. At that width only the ordinary transition delivered
sentinel 2 to the already-open client. The earlier narrow dynamic
trial had lost its original observer after transport handoff. The
receipts for the wide dynamic trial use the `ctl-dynamic-wide` suffix
under the private lab root.

## Native dynamic apply repeated with four worker ports

The same hidden runner reproduced the loss of application polling. Before
apply, SQL had 9 active and 8 staged rows with no dynamic markers. Native
dynamic apply exited 0 in 12.079 s. SQL then had 17 active rows, including
seven dynamic aliases, zero staged rows, and the marker in both Config
and Params. The full row inventories with per-row SHA-256 are in
`ctl-dynamic-narrow-before.sqlrows` and `ctl-dynamic-narrow-after.sqlrows`.

RAC turned off PID 2848 (`c7c496c5-399f-4dea-87cf-6dfd09e504ed`) at
21:16:42.409 UTC. Its listener on 18460 went away by 21:17:43.217 UTC.
Replacement PID 11408 (`d6e732fe-cde6-4729-89ad-6d4017f3cebb`) listened on
18460 by 21:17:46.477 UTC. The other three worker-range ports stayed
allocated to DbDA. The RAC transport probe selected the replacement by
the original client PID 18756's session UUID
`af52fa8e-4739-4b93-8507-bceb8187f627` and its thin-client connection
inventory. The original process had last returned sentinel 1 at
21:17:42 UTC. No application polls followed. The private desktop
observer found a secondary 1C window at 21:17:50.818 UTC. Its text was
unavailable. The heartbeat watchdog terminated only the original
process handle after thirty seconds without a poll.

The window sampler encountered an empty-desktop enumeration error
after the watchdog terminated the client, so the aggregate replacement
record was omitted. The transition journal
through the appearance of the secondary window, the watchdog expiry,
the RAC readback of the replacement, and clean teardown were all
recorded. The lab runner now handles that empty-desktop case. The
raw runtime receipts use the `ctl-dynamic-narrow` suffix. Cleanup
removed the sole registration and left zero owned processes or
listeners. This was the final native control.

## Handoff control results

The table measures the interval from the RAC turn-off response to the
first sample that recorded the replacement listener. All four trials
used the same 8.3.27.2342 XML fixture and original-process observer.

| Publication control | Worker ports | Replacement listener and overlap | Original client after RAC handoff |
| --- | --- | --- | --- |
| Ordinary SQL | 18460–18463 | About 63 s, reused 18460 after the old listener closed | Same PID and session, sentinel 2; 3 confirmed polls |
| Ordinary SQL | 18460–18491 | About 2 s, 18464 overlapped 18460 | Same PID and session, sentinel 2; 3 confirmed polls |
| Native dynamic apply | 18460–18463 | About 64 s, reused 18460 after the old listener closed | No polls, secondary 1C window, watchdog expiry |
| Native dynamic apply | 18460–18491 | About 2 s, 18464 overlapped 18460 | Same PID and session, 25 polls with sentinel 1 |

On this host the four-port range was fully allocated while the old
worker was live. Expanding it let the new worker listen concurrently
and removed roughly one minute from its observed startup after
turn-off. The narrow dynamic control reproduced the original loss
of polls and secondary window, while the wide dynamic control
preserved polling with the old marker. The later technical log below identifies the metadata-generation
mismatch during the failed reconnect. Ordinary promotion
delivered the new marker even on the narrow range. These are native
lab controls with an isolated cluster and a lab SQL transaction for
ordinary promotion. The public Rust CLI remained outside these
handoff trials.

## Technical log of the narrow native dynamic handoff

The 8.3.27.2342 rerun used the same private SQL fixture, four worker ports
18460–18463, built-in observer and 30 s watchdog on an isolated Windows
desktop. The private platform copy contained 2,025 files and 1,017,079,567
bytes. Each file matched its installed source by SHA-256 before adding
`bin/conf/logcfg.xml` to the copy. The log selected EXCP and CONN, plus
the EXCPCNTX companion emitted by the platform. Dumps and screenshots
were disabled. No SQL or authentication fields were configured or found
in the receipt.

The first instrumented attempt ended early because the old listener
vanished between two OS snapshots and the lab runner aborted its RAC
connection read. It did not capture the client failure. The runner was
updated to bound read-only retries to the verified original process
handle's exit, and a fresh registry ran one new attempt. Only one
turn-off command was sent in that attempt. Native import staged 10 rows
instead of eight in the earlier uninstrumented control. The two
additional rows were an unchanged `root` and an empty `deleted` list.
The marker-only fixture still reported sentinel 1 before handoff.
Dynamic apply returned 0 and left 18 active rows, eight dynamic aliases
and zero staged rows.

On 2026-12-01 the original thin client PID 11520 owned RAC session
`930449d1-d266-42c1-8fa8-5793c7428e0f`. The retiring worker was PID
35604, UUID `a996273f-bf28-4070-b7d7-bb49a41e0d70`. Its replacement
was PID 5480, UUID `b2a6c33d-fd9e-43e5-ac12-cebee5417628`.

| UTC | Observation |
| --- | --- |
| 22:07:30.376 | Authenticated RAC turn-off returned 0. |
| 22:08:14.289 | An early worker in the same private binary copy, PID 9428, reported a socket address already in use at `RHostImpl.cpp:862`. |
| 22:08:31 | The original client logged its last successful poll, sentinel 1. |
| 22:08:32.105–22:08:32.903 | The old listener on 18460 disappeared, and replacement PID 5480 began listening on the same port. |
| 22:08:32.538 | The client logged `NetDataExchangeException` with Winsock 10054 on the old connection to 18460. |
| 22:08:34.763–22:08:34.788 | The replacement (`CheckContext.h:111`) and client (`VResourceConnectionImpl.cpp:2578`) logged EXCP `05a83ab3-14ea-4d74-aef1-3128b035c350` for a metadata-version mismatch. |
| 22:08:35.576–22:08:35.616 | The replacement logged EXCP `580392e6-ba49-4280-ac67-fcd6f2180121` for session number 1. The client logged the same exception as unrecoverable for `POST /e1cib/logForm`; `ExceptionWriterUIImpl.cpp:714` recorded that it was shown to the user. The hidden secondary 1C window was sampled at 22:08:35.736. |
| 22:08:49.064 | Authenticated RAC plus the OS listener bound the same session UUID to the replacement. No subsequent application poll succeeded. |
| 22:09:02.081 | The watchdog expired and terminated the original client handle, exit 1. |
| 22:09:18.647 | The sole registration was removed and read back empty. Zero owned processes and listeners remained. |

The platform reported session generation
`42b8c08985d95147b62d5b800a75a59e00000000` and current/latest configuration
generation `c9610fbd32e667409ede39bafe0f096300000000`. The two strings
independently match native stdout from the offline baseline apply
and the dynamic apply respectively. Interpreting the leading 16 bytes
as little-endian GUIDs gives `89c0b842-d985-4751-b62d-5b800a75a59e` and
`bd0f61c9-e632-4067-9ede-39bafe0f0963`. SQL readback found both GUIDs
in that order in `Params.DynamicallyUpdated`, and the second GUID in
`Config.DynamicallyUpdated` and all eight dynamic aliases.

This trace establishes the narrow dynamic failure sequence for this
fixture. The transport reset was followed by a metadata-generation
mismatch on reconnect and then the terminal client error. It does not
establish that every port-constrained handoff has this outcome. The
ordinary four-port control delivered sentinel 2. This was a native
lab trial, outside the public Rust CLI.

Local receipts are `techlog-2342-r2/1cv8c_11520/26120201.log`,
`techlog-2342-r2/rphost_5480/26120201.log`,
`techlog-2342-r2/rphost_9428/26120201.log`, the runtime and transition
journals with suffix `ctl-dynamic-narrow-tech-r2`, and the native apply
and reset logs for that run.

## Managed 2342 startup on the dedicated SQL Server 16 host

On 2026-12-02 an isolated probe called the Rust creator with the installed
8.3.27.2342 binaries. The optimized probe reached `Creation::Ready` in
367.02 seconds with a 900-second startup budget and a 120-second command
budget. The probe SHA-256 was
`26531EA473A8AC07375275ED14FA36C1ED89C3AE082FAE8614E824CF06F6914B`.
It stopped before registration. A separate run recorded successful authorized
administrator mutations and refused both wrong-password and implicit Windows
mutations for the agent and cluster. The first cluster administrator was
registered using the cluster command's own arguments.

A public observed WORKER attempt on `fc6d5281` used a fresh cluster on
ports 19440–19491 and a restored database containing 11 active rows. The
public bulk staging command verified the changed form module and staged
four rows. The worker command stopped at `ras_spawn_confirmed` before
registration. All 15 active and staged rows matched the pre-run snapshot
including their binary bodies. No marker-2 client poll was observed in
this attempt.

## Public thin-client admission on 8.3.27.2342

The `fcae82db` release candidate used the dedicated SQL Server
16.0.1000.6 instance and ports 21840–21891. The public CLI reached its
owned thin-client readiness gate. The observer controller was replaced
before client launch to correct its Windows PowerShell output encoding
and to check the private RAS, agent and registry endpoints plus one
actual working-process listener. The original CLI remained PID 42008.

The 2342 thin client started as PID 23084 and the fixture infobase login
was submitted on its private desktop. That client opened the native
licensing wizard reporting “Не обнаружена лицензия на запуск сервера”.
No first client poll was recorded. An independent SQL readback still
matched all 11 Config and 4 ConfigSave rows, including their binary
payload hashes and headers. This run reached client admission before SQL
publication. This attempt did not reach same-session replacement.

Receipts are in
`C:/oc-work/issue409-worker-current/public-cli-2342/runtime-503bf75b-2ec2-4064-8666-2d5c7ca4251b/controller.jsonl`
and `C:/oc-work/issue409-sql/startup-control/read-21840-client-window.log`.

A subsequent control used the installed 8.3.27.2342 binaries to launch a
fresh native cluster with private filtered ports and a COPY_ONLY restore of
the same SQL fixture. In the normal Windows environment, the fixture's
thin client authenticated and read sentinel 1 twice. Starting the native
agent and RAS with the managed command's minimal environment reproduced the
server-license dialog after successful fixture authentication. Adding only
the common and per-user Windows data directories still produced the error.
Adding only `SystemDrive` to the minimal environment restored the old
client's two sentinel 1 reads. All cases used the same installed developer
license. The managed launcher now derives `SystemDrive` from the directory
returned by Windows instead of inheriting the caller's environment. These
controls did not switch workers or publish the staged rows.

A public WORKER retest built at `ba1acb0e` reached the authenticated
thin-client gate on ports 22240–22291. The original process read sentinel 1
164 times. Before publication, Windows returned access denied while opening
the process behind port 22262. Subsequent TCP scans showed the listener PID
change and then disappear. The run retained the original owner at
`phase=publication/handoff; last_event=load_confirmed`; there were no
sentinel 2 reads. For this failure, the launcher now discards the entire
interrupted capture only when a fresh TCP scan no longer lists that PID. It
still requires the next complete capture to prove every selected listener.

On the `c608a7f3` retest, the client opened the licensed 2342 server and
polled sentinel 1 over the worker's own scoped IPv6 address. Both sides
of the same TCP connection were in the local Windows connection table.
The observer's initial TCP filter recognized only the conventional loopback
addresses. The revised filter matches the two kernel sockets using the same
address, verified against the host's currently assigned addresses, plus the
original PID, executable and poll-path checks. Running the revised query
against that still-live run returned the original client with its creation
time and exact poll path verified.

The public `3f2bb2bd` retest on ports 22740–22791 used the installed
8.3.27.2342 build and the dedicated SQL Server 16.0.1000.6 instance.
Its single thin-client PID 84000 recorded 447 sentinel 1 reads and 34
sentinel 2 reads. An independent SQL comparison verified the exact
promotion of all four staged rows into the expected 11 active rows, and
the stage was empty. The CLI retained PID 59544 with
`phase=publication/handoff; last_event=publication_retained_unproved`.
The graceful completion signal was absent. The protected journal's original
handle showed `commit_confirmed` and `handoff_command_confirmed`, followed
by the refusal `managed connection inventory contains an unclassified nil
infobase`. There was no replacement or post-handoff observer receipt. The
replacement wait now discards that incomplete sample and repeats the whole
authenticated observation within its original deadline. This leaves an
unclassified connection ineligible for admission. The original owner and
committed lab database were preserved for diagnosis.

The public `6c28c02a` retest used 8.3.27.2342 and a separate SQL Server
2022 database on build 16.0.1220.3. The journal confirmed publication,
replacement of worker PID 10664 by PID 34640, and continuation of RAC
session `2b784a0e-a5ce-4041-9bc1-979f2593aed0` in thin-client PID 13208.
The server call count advanced from 104 to 565. The observer verified three
post-replacement polls and exited normally. The journal then recorded
`cold_shutdown_intent` and `cold_shutdown_unproved`, with no stop intent
for either anchor. The CLI retained its original process, so cluster
shutdown remains unproved.

The public `caa999a1` repeat used another copy of the prepublication
fixture on the same pair. It replaced worker PID 37128 with PID 36192.
Thin-client PID 12640 kept RAC session
`5719d001-403b-4ce7-9000-8e0a794d809d` and the same creation time. The
server call count advanced from 138 to 717 and the client closed normally
after three verified post-handoff polls. The independent SQL comparison
confirmed the exact promotion of four staged rows, leaving 11 active and
zero staged rows. Cold shutdown stopped before any stop intent because
the TCP sample listed PID 53628 on port 22962 after the CIM process sample
had omitted it. The CLI retained the original owner. The shutdown census
now discards that sample only when a fresh TCP read no longer lists its
PID, then requires a complete new census within the same phase deadline.

A later repeat of `8ce1352d` replaced worker PID 63880 with PID 68712.
Thin-client PID 65684 and RAC session `643790cb-ac7d-432d-9c03-7606358ab170`
remained the same, calls advanced from 180 to 991, and the original client
closed normally after three verified polls. The journal reached
`cold_descendants_retained` and then refused the first stop. The TCP
sample contained PID 79308 on port 23162 without a matching CIM process.
A listener can appear between the two reads. The shutdown controller now
repeats a complete census after this specific mismatch within the phase
deadline. Any change to the graph between handle acquisition and the
first stop also requires a fresh graph and fresh original handles.

On `3300d8bc` with earlier private owners stopped, the public command
replaced PID 51424 with PID 62944. Client PID 4484 retained RAC session
`3e25acf5-9508-4004-9462-ac012db19acf`, advanced its server call count
from 114 to 566, and closed normally after three verified polls. The
cold graph reached descendant handle acquisition and refused before any
stop. Subsequent read-only checks bound the original anchors and the
current manager, worker, and helper. The helper PID changed from 89276
to 44736 during those checks. A failed descendant binding now requires
a new complete graph when that PID is absent in a fresh census. A PID
that remains present still requires its original handle and identity.

`53272d77` replaced PID 86952 with PID 90088 and preserved RAC session
`da6faee3-9620-49e5-a3c1-be733e138ac2` in client PID 62744. Its calls
advanced from 113 to 581. The client exited normally. Before any stop
intent, the original collector refused a CIM row for `dbda` PID 50720.
It had a birth time and the original agent as its parent, with executable
and command line missing. PID 50720 was subsequently absent. A promptly
completed collector with this exact typed refusal now permits a new
census under the same shutdown deadline. Only a complete successful
census can authorize a stop.

On `14ca7228`, the original client closed normally after the replacement.
The cold graph hit its deadline before the first stop. The protected
shutdown now checks the stable graph across two censuses and binds each
current helper by full identity and membership in the original Job.
It checks the current kernel Job membership again immediately before
stopping the spawning anchor. A helper that has already exited is
confirmed through its retained original handle.

## Public WORKER acceptance on 8.3.27.2342

On 3 December 2026 the Windows x64 release binary built at `9b3d226e`
ran the public managed WORKER activation against an isolated SQL Server
2022 database, build 16.0.1220.3. The binary SHA-256 was
`E19592B278A90E32735C31405640172AE2FC96D7263CA2C4433F421E02BB73ED`.

The original thin client PID 73484 and its creation time remained the
same. RAC session `0f056f35-1fc7-4791-ba17-53b81785d73b` moved from
worker PID 89564 to PID 61044 and its server call count advanced from
114 to 587. The original client verified three polls of the new
generation after replacement was confirmed and then exited normally.
The independent SQL comparison matched the exact postimage, with all
four staged rows promoted, 11 active rows and zero staged rows.

The CLI exited 0 after confirming the stop of four original processes,
closing its network filters, and recording `cold_shutdown_confirmed`.
An independent TCP read found zero listeners in the private port range
23640–23691. The configuration, client continuity, and cluster shutdown
were all checked within the same public CLI invocation.

## Review follow-up: shutdown and poll-file contention

The protected shutdown seals the original no-breakaway Windows Job before
collecting the final process graph. The zero active-process admission limit
rejects new child processes while existing processes remain available for
identity checks and per-handle stops. The Windows regression starts an original
process in the Job, seals it and then asks that process to spawn a child.
The child never runs, while the original still runs and exits.

The first review rerun reached the administration mutation challenge, where
Windows returned mismatched Job process counts. The CLI retained the owned
runtime before publication. An independent snapshot confirmed all 15 SQL
rows were unchanged. Job inventory now resamples mismatched counts for up to
140 ms, and still refuses if no complete bounded list is available.

Install the [built-in observer module](../../../scripts/apply-lab/worker-observer/ManagedApplicationModule.bsl)
in both fixture generations. The observer retains the original poll when an
exclusive append-open is blocked, then retries it on the next timer tick.
It preserves the timestamp and writes that record before collecting another poll.
For the overlap check on 8.3.27.2342, start the original thin client on the
marker-1 fixture and wait for two polls. Open its log with read access and
read/write sharing for four seconds. The log stays unchanged while this handle
is open. The first new record after release has its original timestamp from
inside that interval, appears exactly once, and is followed by a fresh poll.
The same client then closes with exit code 0.

## BSP scheduler census on 8.3.27.2342

On 5 December 2026 a managed WORKER run against an isolated BSP
3.1.11.309 database on SQL Server 16.0.1220.3 reached `load_confirmed`.
The original thin client read the old marker. The authenticated connection
census then encountered an unclassified nil infobase before publication.
The independent SQL snapshot still matched all 16 staged rows and showed
zero generation overlay rows in `Config`.

A separate native cluster on the same pair observed a `JobScheduler`
connection consistently while the thin client polled using HASP. It had a
nonnil connection UUID, the original RAC worker UUID, a nil infobase UUID,
and `conn-id` and `session-number` both equal to `0`. The classifier admits
this exact scheduler shape on 8.3.27.2342 with an already verified worker.
The regression rejects an unowned worker, another profile, nonzero numbers
and a different spelling of the application token.

The subsequent integrated run with the #345 body cohort reached the public
CLI's committed, handoff-proved result. The original client PID 48392 kept
RAC session `662b41d5-cd7d-453e-84e8-bff1aae33b1c` while worker PID 76948 was
replaced by 35232. Server calls advanced from 113 to 517. The client closed
normally, `cold_shutdown_confirmed` was recorded, and the private listener
count was zero. All 16 staged digests matched the final ordinary `Config`
rows and the stage was empty. The graphical-template consistency control in
#345 remains open: 42 of the polling samples between commit and replacement
observed the new template with old module bodies. The old and new stable
counts were 381 and 78.
