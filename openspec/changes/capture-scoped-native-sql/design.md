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
