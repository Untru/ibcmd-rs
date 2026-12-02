# Initial publication of measured registry-only root families

The independent public clean-room native cohort (8.3.27.2214 and
8.5.1.1529, auxiliary control and mixed reference in each) contains 35/38
top-level objects from DocumentNumerator, EventSubscription,
FunctionalOptionsParameter, HTTPService, Interface, SessionParameter,
StyleItem, WebService, WebSocketClient, XDTOPackage and (8.5) PaletteColor.
The two mixed references change only the metadata registry among all 16
search-information cache payloads and DBNames. Their complete logical
record and native service snapshots are retained outside the repository;
manifest SHA-256 `1e7885aca063e88f99a46a7dc48a8656e387c81aa3e0350b2fd241dbf5d3867b`.
They contain no owned child objects and no separately stored assets for
these root owners. Four EventSubscription source/handler combinations that
require further dependencies are not covered by this measurement.

The immutable descriptor context must also bind the actual stored
configuration shape. In the 2.21 XML dialect, an 8.5 database can retain the
8.3 layout (including legacy color and font records); that differs from a
modern-layout database even when their StyleItem XML looks identical. The
initial verifier reads the already decoded stored root's `ConfigurationShape`
and passes that exact layout to the closed compiler. It does not derive this
value from a fixed virtual path, a global path-keyed cache, host files, or
compatibility alone. The regular on-disk source compiler retains its existing
layout-selection behavior. Two independently bound contexts may share a
virtual path without sharing their layout decision.

Admit only the measured descriptor-only envelope through the portable
initial planner. Decode through the existing schema/model readers, build
the typed configuration descriptor context from the actual staged root and
objects, and round-trip each admitted descriptor through the same existing
writer. Require complete semantic AST equality, root/descriptor identity,
valid registry name and localized synonyms, unique same-family identities,
and absence of unrepresented generated types, owned children and auxiliary
assets before publication. Other metadata families and unknown descriptor
variants remain refused. A platform-native XML formatting difference does
not excuse a different stored descriptor tree.

Extend only the existing initial registry traversal and canonical class
lookup, using the schema-owned WebSocketClient family identifier; preserve
all existing service generators, allocation, ordering, row framing and
three backend publication contracts. Each admitted root gets exactly the
measured root record and its measured flags. No backend-specific metadata
semantics or name-specific case is introduced.

Permanent tests generate the two-profile cohort from the pinned public
fixture sources plus synthetic dependency descriptors, verify the whole
registry and all unchanged service payloads/schema/DBNames, and exercise
refusals for an altered envelope/unknown field, unbound asset, and duplicate
owner. Replay the four saved native controls independently. Full live
public cycle and remaining family/child/body coverage require separate
evidence; this is not the entire #817 scope.
