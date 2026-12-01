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
| `ragent.exe` | 8.3.27.2342 | `4727f6fbcd34d7b7642eaf1dd28d122eadd518d862b193f1ce675f406df55c590` |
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
| Agent | Wrong password | −1 | 0 | 106 | `ce06cef451324dd69e2563a5a1e87cc13b5adbe8da5406e730fdbe45736e309b` |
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

## Worker inventory handling

The Rust managed observation inserts every `infobase` UUID into its loaded
set. A future 2342 implementation needs explicit classification for the
observed nil-infobase `RAS` and `AgentStandardCall` management rows. The lab
control had one authenticated test registration, a stable process UUID bound
to the native executable and private listener, and exact management application
names with zero `conn-id` and `session-number`. The observed idle thin-client
session had a nil process UUID. Its separate nonnil infobase connection rows
established worker attribution. These observations apply to 2342, and the
current creator admits only 2214. No production exception is included.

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
