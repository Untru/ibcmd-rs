# Direct activation certificate policy (F12, partial)

## SQL Server 17.0.1155.3 control, 2026-12-01

The local SQL Server instance presented a certificate outside the Windows
trusted chain. With ODBC Driver 18, `sqlcmd -S tcp:localhost -E -N -l 4 -b`
returned 1 with an untrusted-chain error before executing the query. Adding
`-C` returned 0. The same connection reported product version 17.0.1155.3
and `encrypt_option=TRUE` for `@@SPID`. This measures encryption and the
effect of explicitly accepting the lab certificate. A successful connection
to a CA-trusted server is a separate control.

On a disposable native 8.3.27.2342 database, `mssql-dump-config` returned
1 with certificate validation and 0 with `--trust-server-certificate` on
each backend (built-in and external tools). The native fixture contained
eight active rows and an empty stage.

The diagnostic staging commands now expose the same option through shared
CLI arguments. With an external tool the default leaves out the trust override.
The observed refusal used ODBC Driver 18; older tools can have different
encryption defaults. In a separate CommonModule fixture the external-tools
`mssql-stage-common-module` command rejected the untrusted certificate
and left nine active rows and an empty stage. Repeating the same command
with explicit trust succeeded and produced five staged rows. The
standalone source-object stage and dump already validated by default in
`c948ca97`. The description below records the October implementation.

`mssql-activate-staged-main` now propagates its existing
`--sqlcmd-trust-cert` setting into the SQL handle used for actual row capture,
preflights and execution. With the option absent, certificate validation stays
enabled; with it present, the caller explicitly accepts the server certificate.
Both sqlcmd query and script builders add `-C` only for a trusted handle. The
built-in client receives the same policy; bounded binary capture already uses
that handle's policy. Profile verification and execution no longer disagree.

High-level source apply now supplies its explicit SQL handle to active export,
source staging and dry-run parity preparation. These paths use the same requested
certificate policy as profile verification, preflights and activation. Main
source apply therefore no longer requires `--sqlcmd-trust-cert`: the option is
an explicit choice, and absence keeps validation enabled. The original standalone
dump/stage/audit entry points retain their legacy defaults. RAC password
command-line handling also remains open.

A regression constructs both client/tool handles without any connection or
process launch, checks both certificate choices and verifies the actual query
and script argument lists. Legacy stage policy is checked separately. This is
policy propagation coverage, not a live certificate-chain acceptance matrix.

The source-apply regression exercises actual dump, stage and parity entry points
with a supplied read-only SQL trap for both certificate choices. Each route
reaches that supplied handle; a refused preparation read prevents any write.
Both built-in/tool constructor choices are checked without opening a connection.
The first test fixture omitted required CommonModule properties and failed before
the stage SQL read; a valid XML fixture corrected that test setup. No product
fallback or certificate validation was relaxed to pass the test.

Independent review found that four export TSV reads and binary `bcp queryout`
still used their legacy trust setting despite the supplied handle. These reads
now use the handle policy: sqlcmd receives `-C` and bcp receives `-u` only when
trust is explicitly enabled. Standalone callers still supply their legacy trusted
handles. A regression enters all five actual fetch paths with uniquely missing
tool executables and captures the real journalled arguments for false/true;
it reproduced the old forced `-C` failure, then passed after the repair. No SQL
connection or successful subprocess launch is involved.

The extension CAS aggregate preflight also uses that supplied handle policy;
its actual sqlcmd argument capture is checked for both choices separately.
The meaning of bcp `-u` is documented by
[Microsoft's bcp reference](https://learn.microsoft.com/en-us/sql/tools/bcp/bcp-utility?view=sql-server-ver17#-u).
