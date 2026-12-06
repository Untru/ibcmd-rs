# Own settled local extension property update (#902)

Recover the measured property transition and physical receipts from `1946913cf`,
`77159be86` and the later property replay evidence, without importing the old
monolithic branch. An update targets an existing exact named local extension.
It is not extension creation, installation, schema migration or authorization.

The protected active registry and CAS readers in the current architecture own
layout, complete generation, identity and graph admission. Decode and validate
the entire selected property envelope, including any observed counted profile
encoding. Apply only explicitly requested measured fields; keep the active CAS
digest and unselected bytes unchanged. Prior-version stamps derive from the
selected actual physical preimage, not application metadata or a guessed epoch.
An identical desired state is an own no-op. Unknown scopes, pending/staged
generations, ambiguous identities, unexpected storage state and remote or
managed routes fail closed before publication. No automatic security change.

File uses the existing bound write session and verified atomic replacement;
PostgreSQL/MSSQL use one explicitly locked transaction, exact selected
predicate and whole registry postimage receipts. CAS, unselected registry rows,
schema, service records and application rows must remain unchanged. Only the
selected row receives the measured backend update clock/rowversion. Preserve
the existing bounded compatibility publication decoder; do not broaden other
routes merely because the local property reader understands a named profile.

Acceptance: independent normalized wire witnesses before implementation, real
compact File controls for both 8.3.27.2214 and 8.5.1.1529, synthetic SQL
transaction faults and protected preimages, live disposable SQL controls where
authorized, and the existing full CI and policy guards. No native process,
new dependency or persistent installation state is involved.
