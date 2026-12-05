# Complete existing-extension File staging

The File backend consumes the admitted whole `BundleStagePlan` and changes
only `CONFIGCASSAVE`. It does not create, delete, activate, or rewrite any
registry record, security profile or active CAS content. This stage primitive
requires an independently verified source/metadata plan; it does not establish
source equality or activation compatibility by itself.

Historical read-only File controls for the exact 8.3.27.2214 and 8.5.1.1529
profiles contain a native extension-version import from an active settled
one-extension database. The three new namespaced `CONFIGCASSAVE` rows in each
control have attributes 0, PartNo 0, and the exact packed byte count as
DataSize. Creation and Modified are the same local civil-clock second for
all three rows. The other 69 table descriptors, records, blob and index
objects and counters are unchanged, including all nine active CAS rows and
the active registry. An older clean-room two-extension staged fixture also
contains two complete namespaces with the same row layout. These historical
observations bind the physical File stage layout, not a general claim about
the semantic admission of arbitrary new configuration images.

Capture and publication acquire the normal exclusive File writer lock. All
registry fields, complete active reachable CAS graphs, the full settled
service-state guards and the immutable main base descriptor graph are read
from that same held descriptor. The existing whole-file descriptor/byte
fingerprint binds both the base and target generation. Recompute the complete
capture at the publication lock, compare the exact plan preimage, and check
source custody immediately before preparation and again at the existing
atomic File mutation's final publication guard. A no-op plan checks both
source and target without replacing the file or creating recovery data.

One `Mutation::Config` writes exactly the combined stage rows, using a single
local timestamp sample. The existing guarded writer retains the complete
preimage backup, checks index and row readback, and checks source and target
again before publication. Nonempty prior stage, ambiguous local inventory,
unknown profile, incomplete content graph or any source/target drift refuses.
The regular explicit bounded research APIs remain unchanged; the new owned
source operation uses checked representable allocations and cancellation.
