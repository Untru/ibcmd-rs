# Protected 8.3.27.2342 startup census skew

A private Windows Job on ports 19540–19555 started the exact 8.3.27.2342
agent and RAS without SQL, a public owner, or a worker handoff. The
readiness hint first saw the original Job-owned `rphost.exe` listener.
A controlled delay after the product's projected CIM query expanded
the interval before the native IPv4/IPv6 listener sample.

The first run saw the old `dbda.exe` disappear and its replacement take
over ports 19544 and 19545. The replacement's PID 48432 was absent from
the old CIM inventory and present in the original Job. A fresh CIM
query confirmed the exact image and agent parent. Its birth FILETIME
134406798750156470 followed the recorded CIM completion FILETIME
134406798731900763.

A second run reproduced the same transition after readiness. The fresh
helper was PID 57660, born at FILETIME 134406800690972760 after the CIM
completion FILETIME 134406800685024517. A query-only probe compiled from
the production Win32 helper confirmed its exact `dbda.exe` image and
original Job membership. The wrong-image and later-cutoff controls
both refused. Fresh CIM and TCP agreed on its identity. Job teardown
left zero live processes or private listeners and closed the 288
dynamic WFP filters. The same run observed an unforced earlier dual
birth before the initial worker was ready.

The retry applies only before authenticated startup completes and uses
the existing shared deadline. It discards the whole original
CIM/TCP/CIM pair once. The replacement pair must satisfy the unchanged
authority gate before any RAC dispatch. The older WORKER refusal's
original samples were unavailable for attribution.

Local receipts:
- `C:/oc-work/issue409-f12/9f508590-9814-436f-86dc-fb4e9e9a47df`
- `C:/oc-work/issue409-f12/97b7551a-ae6b-47b6-b59e-19b15ca0d4b1`

## Retained owner bracket

The startup check now takes three TCP snapshots around the two original CIM
censuses. Each selected listener has a retained query-only Windows process
handle, the original Job, and an exact pinned platform image. A missing
listener is eligible for resampling only when the retained handles prove
a birth or exit inside that observation interval. The whole pair is
discarded. A fresh pair must pass the original ancestry and endpoint
checks in the same absolute startup budget before RAC can run. A live
foreign listener is refused with its PID, port and observation phase.

A second private no-SQL Job on ports 19560–19575 tested the production
Win32 snapshot code on real helper churn. PID 59500 exited in the
retained interval, PID 47376 was born in it, and original worker PID
57068 remained unchanged. The retained handle supplied the exit timestamp.
The Job reached zero processes and zero selected listeners. All 288
temporary WFP filters closed. See the local receipt under
`C:/oc-work/issue409-f12/6a60ca5b-9cc8-4dfa-8c83-b8b20304ffa1`.

The no-SQL pre-administrator stress on ports 19540–19555 completed 24
consecutive production census brackets followed by signed native
`rac agent version` reads. Each returned 8.3.27.2342. The reads took
310.877 seconds in total, between 7.121 and 25.829 seconds each. The
private Job and filters were released, with all selected ports free.
The local receipt `C:/oc-work/issue409-f12/endpoint-stress.out` has
SHA-256 `076E6CBCE28ECF3D2CBD4B0968BC9E7CBF48DFF83CCF027C982661E8164D256B`.

The diagnostic run used its own 360-second bound. An earlier diagnostic
with 240 seconds completed 22 reads and stopped at its deadline. A
separate full internal startup using the original 120-second limit
confirmed the agent administrator and reached cluster administrator
intent before its deadline. The product startup deadline is unchanged.
The stress did not register a database or exercise a public WORKER.

## Initial RAS spawn on the public CLI

The Windows release built from `6c8b9b59` had SHA-256
`E574820A0E2E58E1F17AA0ABF1415B707F21767C84938ABD11098F96BAFFD738`.
On 8.3.27.2342 the public WORKER on ports 19840–19891 recorded
`ras_spawn_intent` and refused a listener on port 19860 whose PID
was absent from the process snapshot. The listener PID was 68196.
A later read found a running rphost with that PID. Authorization at
the original observation instant remained unproved.

The refusal preceded database registration. An independent comparison
matched all 11 active and four staged SQL rows against the snapshot
taken before launch. The retained CLI PID was 55716. The 24-read
check above exercised the stable cluster; it did not cover this
earlier RAS spawn census.

## Initial agent and RAS census

A later public refusal reported missing listener PID 68196 on port 19860
after `ras_spawn_intent`. The process was still alive and identified as
`rphost.exe`. The original snapshots were unavailable for retrospective
attribution. Protected 2342 now uses the retained TCP/CIM/TCP bracket
when binding the original agent, original RAS and initial worker.
Only the pinned `rmngr.exe` on the cluster port, or pinned `rphost.exe`
and `dbda.exe` on worker ports, can qualify as in-interval transitions.
The anchor PIDs still require complete CIM identities and direct
original-handle binding.

Four fresh private 2342 attempts reached `ras_spawn_confirmed` before
any RAC command, administrator operation, registration or SQL access.
The controlled second attempt paused between CIM and TCP. It discarded
two interrupted samples and bound the original RAS from the third.
The four attempts took 39.287, 67.465, 63.263 and 52.958 seconds. Each
released its original Job and left the selected ports free. The local
receipt is `C:/oc-work/issue409-f12/early-anchor.out`.

## Initial default worker binding

The public release at `2cadbec0` on ports 200xx stopped after
`cluster_confirmed` before `protected_default_worker_bound`. Its generic
utility failure redacted both arguments and output. The original process
and TCP snapshots were unavailable, so the historical failure could not
be attributed to a provider error or a selected process row.

The collector now reports only exact generated records with a dedicated
exit code, empty stderr, and a single whitelisted line. A query failure
includes the operation, HRESULT and CIM status. Incomplete process
identity records give the selected PID and missing fields. Foreign or
invalid identity and unproved utility termination still refuse. An
observed, terminal Win32_Process query failure during protected startup
can trigger at most two complete new TCP/CIM observations within the
original deadline. No partial observation authorizes a RAC operation.

The exact Windows PowerShell hosting the production collector was tested
with a deliberately nonexistent CIM class. It returned exit 79,
`IBCMD_CENSUS_V1 CIM_QUERY -2146233088 5` and zero stderr bytes.
This control validates provider error reporting and gives no evidence that
the 200xx failure had that cause.

Three separate 8.3.27.2342 protected native creation attempts reached
`protected_default_worker_bound` in 101.220, 182.582 and 211.224 seconds.
They used fresh private runtime roots and ports 19540–19555. A temporary
harness stopped immediately after the production binding and abandoned
the original Job. A readback of all closed journals confirmed
`cluster_confirmed` and `protected_default_worker_bound`, with no admin
or registration intent. All selected ports became free after each Job.
The private test did not use SQL or launch the public WORKER CLI.
The local receipts are `C:/oc-work/issue409-f12/default-worker-probe.out`
and `C:/oc-work/issue409-f12/default-worker-journal-receipt.json`.
