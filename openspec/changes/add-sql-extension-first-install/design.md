# Design

The existing SQL activation path updates a known `_ExtensionsInfo` identity;
it is not a first-install path. An empty registry is an intentional distinct
precondition. Expose a validated pure first-install identity/registry preflight
to the future executor. Use the same profile admission and lock/visibility model
as extension activation, the same typed CAS/digest pipeline, and a checked
transactional preimage/postimage. Do not add a permissive registry-write shortcut.

The #817 descriptor branch already proves a root and default Role graph for
8.3.27.2214 and 8.5.1.1529. It does not prove first SQL publication, and the
existing SQL extension write capability admits 8.3.27.2214/8.5.1.1150, not 1529.
Thus exact-profile acceptance is incremental. A structurally valid CFE does not
prove an active registry entry is admissible. Native captured creation samples
include opaque descriptor bytes and service transitions; never fabricate those
as a substitute for demonstrated semantics. Unknown required values or an
unproven publication profile cause a refusal before any write.

Read-only licensed runtime applicability is now independently measured on all
three exact builds: the original and updated own packages pass the platform's
transient extension check in whole-infobase scope. This closes the parser and
applicability question only. The first persistent registry/service lifecycle,
including first structural publication and exact write admission on 1529,
remains a separate requirement; do not infer it from applicability.

For the first physical namespace, reuse the shared additive allocation model
only after admitting the complete physical DBNames census. The increment is
consumed by the existing measured MSSQL transition from a registered,
code-only extension to owned storage: main and shared system rows are
mandatory, every other captured names row must be complete, the counter must
cover each retained mapping, and a newly allocated identity cannot be reused
from another ledger. The existing active-metadata and exact-profile checks
remain prerequisites. This is not the first registration of an extension.

Acceptance uses the generated Coverage main tree and CovCombined 1.2.0.7, then
Version 1.2.0.8 with new own catalog/register and added document attribute.
Verify actual stored IDs, references, values, data types, metadata, inactive
stage cleanup, and no-op repeated apply using ibcmd-rs and read-only SQL checks.
Keep any already captured native witnesses immutable. No native CLI imports,
exports, or fallback; do not reuse stale/offline SQL databases.
