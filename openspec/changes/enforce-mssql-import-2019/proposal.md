# Guard direct XML import on SQL Server 2019+

## Why

The direct import route can fail on older engines before it explains its supported
SQL contract (#572). A prepared source comparison also needs to remain bound to
the exact target and bytes that the publication transaction consumes.

## What changes

- Require SQL Server 2019 (15.x) or newer before database preparation writes.
- Read initial results without server-side JSON and retain the caller's TLS and
  certificate policy, with no automatic retry under weaker settings.
- Admit only the built-in encrypted TDS transport; refuse the external sqlcmd/bcp
  backend before process launch or a database request, for either trust setting.
- Bind preparation to complete Config/ConfigSave and dynamic Params state and
  reject concurrent changes under publication locks.
- Compare every prepared staged part's complete SHA-256, size and identity before
  atomically replacing ConfigSave. Keep full source-tree verification enabled.
- Measure import, native apply and the full cycle separately on SQL Server 2019.

No SQL Server 2012 support or new 1C apply profile is introduced.
