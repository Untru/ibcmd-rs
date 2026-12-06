# PostgreSQL main export queries

The existing shared native export-query implementation already reads File and
MSSQL and the generic dump pipeline reads PostgreSQL rows. Reuse these paths;
do not implement another XML inventory, status comparator or object exporter.
Remove the PostgreSQL-specific route refusal only for the three main queries.
Retain explicit refusal of other unsupported DBMS and extension targets.

Resolve the target exactly once. The existing implicit platform probe retains
its PostgreSQL snapshot in the connection configuration; transfer the single-use
carrier to the same `dump_args` used for the query, as ordinary full export
does. Without a probe the dump reader obtains one fresh snapshot. Never query
twice to infer a profile and then publish another generation. CONFIG and
CONFIGSAVE are selected under read-only repeatable read, with the existing save
route's ACCESS SHARE locks before the first read. Set `search_path` to the system
and public namespaces and disable filtering by row security (error if the role
cannot read the full input). A stored-only read locks only CONFIG, not CONFIGSAVE.
Share the existing metadata-check catalog admission: selected relations must
be ordinary local tables, with no inherited/partitioned rows or row security.
Read only those schema-qualified relations after admission. A genuinely empty
effective inventory has no compatibility root; retain the same empty snapshot
and use the shared default format, while nonempty missing-root data still fails.

Require an exact BEGIN completion in transaction before the protection and
row queries, and confirm the held transaction around each query. Each
protection statement must have its one expected SET or LOCK TABLE completion
and no result rows. Each SELECT must have exactly one SELECT completion whose
row count equals the delivered rows; a held transaction alone does not prove
that a statement completed or that its rows were complete. A successful
read is exposed to the export or compatibility probe only after the exact
COMMIT completion and idle transaction state. A ROLLBACK completion is not
COMMIT, even without an error response. Refuse an unconfirmed read or
completion, roll back a known open/failed transaction, and close an undrained
session or a session whose rollback cannot be confirmed. Stored-only save
uses the same receipt checks without widening its input set.

Use the existing output protocol, including guarded writes and strict selected
object publication. Source/read failures and unsupported scope cannot be
treated as empty inventory or an empty selection. Preserve the prior output.

The previous regression for the intentionally unsupported PostgreSQL route is
replaced with stricter connection-failure/no-output assertions and positive
wire-level replay of a native clean-room stored configuration. These exercise
real public CLI routing, exact query count/ordering, complete output bytes and
bad-selection refusal without relying on a local PostgreSQL installation. They
do not substitute for the native PostgreSQL acceptance runs on 8.3.27 and
8.5.1; those remain open until actual database and native comparisons pass.
