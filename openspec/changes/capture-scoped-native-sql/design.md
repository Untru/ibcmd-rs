# Strict physical file witness

`snapshot.ps1 -StrictPhysical` is opt-in so existing logical readers keep their
15-column file rows. A second `physical/<table>.tsv` records each of the seven
SQL file-layout columns, exact UTF-16 filename identity, header CLR types, NULL
payload state, stored length, full SHA-256, content-addressed blob reference and
a hash binding all headers to that payload. `DataSize` and every later part's
headers are retained as returned; no total-size or first-part rule is inferred.

The SQL reader uses SequentialAccess and GetBytes chunks of at most64KiB.
Each part is spooled on task storage, streamed into the blob pack and hashed.
The compatible joined view has an incremental full hash and at most32MiB of
spool/decode memory; larger logical files never become payload-sized arrays.
All physical parts still retain their full bytes. Duplicate/reversed/gapped
parts, non-binary filename ordering, unexpected file-layout columns, incomplete
reads and explicit row/part/blob budget exhaustion refuse completeness.

Generic service-row reads also check LOB lengths before allocating their
bounded logical values. Their existing logical hash/summary format is retained;
the new physical sidecar format specifically covers file-layout service tables.
It does not redefine SQL value semantics for other service layouts.

Required reused blobs are rehashed, new blobs are checked against the raw-byte
budget before writing, and the index is flushed before meta.json is published.
An incomplete marker survives any failed strict snapshot. A bounded read-only
verifier reconciles complete column/table/row inventories, header hashes and
each referenced full payload. The physical diff reports later-part changes
independently of joined rows. Artifact gating and blob verification remain
prerequisites; neither establishes native provenance or completes #336.

The source change has offline synthetic proof only. The preserved historical
native trace remains bound to its earlier source bytes. Actual SQL reader and
ERP native acceptance on this new source must be measured separately.

The independent verifier uses the three identity/payload column names only to
discover file-layout tables. It then checks their complete column inventories:
exactly seven distinct known names, including all four headers, even for an
empty table. Extra, missing and duplicate metadata rows refuse verification.
Physical SQL column order may differ because the writer selects the seven
fields explicitly by name. The existing canonical header-type admission stays
unchanged; generic non-file tables do not acquire a new layout policy.

# Scoped native capture

Capture SQL connections use the existing System.Data.SqlClient dependency with
Encrypt enabled and certificate validation by default. Optional SQL login
credentials are read from an explicitly named environment variable and passed
as SqlCredential. No new login, permission or global server setting is created.

The trace accepts either its existing database scope or an explicit positive
native client PID. PID scope cannot combine with a raw predicate or all-database
scope. The private controller holds native at its password-stdin boundary until
the scoped XE session is running. A tiny disposable control must prove that
actual native sessions/phases are captured before any ERP measurement. Missing
child/session coverage is a failed control, never an inferred complete trace.

XEL storage defaults to the capture output and can be set explicitly. New labs
use F exclusively. SQL physical file creation is separately labelled when a
database must be precreated on F before native initializes the infobase.

Strict physical snapshots retain every service row's typed complete canonical
values, per-part headers and full binary hashes, with complete blobs under
explicit budgets. Legacy joined row summaries remain available for existing
analysis. Budget/row omissions must be visible and disqualify strict evidence.

Raw XEL/XML/TSV, measured loss counters, confirmed stop, event order/counts,
before/after schema/rows and independent readback are separate obligations.
The portable artifact gate never certifies semantic acceptance. Public findings
contain reviewed aggregates and hashes, not application XML/BSL/UUIDs or paths.
