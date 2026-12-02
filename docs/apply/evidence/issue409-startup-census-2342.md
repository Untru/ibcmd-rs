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
