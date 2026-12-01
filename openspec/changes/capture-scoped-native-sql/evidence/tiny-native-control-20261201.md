# Tiny native process-scope control — NOT whole #336

Measured on SQL Server `15.0.2210.4` / native `8.3.27.2214`, on a new disposable
SQL database with newly created F-drive data/log files. No ERP input was loaded.
The existing authorized SQL login was used; no account, permission, server
security or network setting was changed. Physical SQL database creation and
native infobase initialization are separate labelled operations.

The native process was held at `--request-db-pwd` stdin; a server readback found
no SQL session for that PID before capture. XE then selected that exact client
PID across database contexts; only after readiness was the password delivered
through stdin. The password is absent from arguments, connection strings and
published artifacts. Capture inspection connections explicitly require
encryption; the actual connection reported encryption TRUE and the expected
existing SQL login. Default certificate validation refused the local self-signed
certificate; explicit certificate trust retained encryption. Native's platform
connection policy was not changed.

The native and trace commands returned0. That alone was not accepted. Independent
readback of all raw RS-framed XML records and the compressed parsed TSV proved:

- 848 raw events and848 parsed events, sequences1…848, zero gaps or duplicates.
- Every raw event belongs to the owned native PID and new task database, across
  two native SQL sessions; no foreign client or database event is present.
- 405 statement,332 batch,93 RPC and18 user-transaction events.
- The complete actual72-table schema equals the distinct CREATE TABLE set in
  the raw events, rather than an inference from a successful command.
- All event timestamps fall in the capture window; complete gzip reads/CRC and
  record termination are valid. No parsed statement was truncated.
- Measured dropped-events, dropped-buffers and largest-dropped counters are0.
  Stop is confirmed, the exact owned XE session is absent after cleanup, XEL
  files remain under the owned F lab and rollover capacity was not exhausted.

The companion [machine record](tiny-native-control-20261201.json) pins native,
capture-source and raw-artifact hashes. Raw XEL/XML/TSV, command receipts and
database identities remain private for independent review. No application
XML/BSL/UUID, private path, server identity or credential is published here.
The exact measured capture source files are archived privately. After capture,
two trace documentation comments were corrected; all executable code is identical.
Both measured and current file hashes are disclosed rather than silently rebinding
the measurement to changed bytes.

Failures are preserved separately: a first setup's numeric parser included SQL's
USE-context message and refused before native started. The successful capture's
first private verifier incorrectly treated the RS-framed stream as one XML
document. Correct readback reanalyzed those same immutable artifacts; no native
retry or replacement capture was used to hide that verifier failure. A separate
connection probe initially tested a credential property after Open instead of
the server's actual login/transport; direct server readback supplies the proof.

Offline failing-first controls exposed missing mandatory encryption, missing
SQL-credential construction, ambiguous process scope and an ignored failed-stop
marker. After correction,48 portable controls pass. The existing Windows path
escape test originally failed for missing symlink privilege; a real directory
junction exercises the same boundary without changing machine privileges or
skipping the test. No new dependency or vendor change was introduced.

This is controller preparation. The ERP УХ input identity is established, but
the two missing ERP attribute/new-database traces have **not** run. Strict full
physical service-row/per-part evidence, those measurements, complete write/phase
analysis, aggregate CI and independent final review remain required. Do not
close #336 from this tiny control or an artifact-gate exit code.
