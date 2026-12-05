# Initial enumeration planner

The initial planner consumes validated Enum descriptors and their schema-owned
EnumValues collection. It emits owner/value registry preorder, the complete
DBNames and schema entries, all sixteen SI caches, and typed initial records
through `ibcmd_restructure::initial::enumeration`. Empty enumerations still
contribute a physical table and an empty, definition-bound record group.

All Catalog, Document and Enum root table identifiers are allocated before
owned members. Existing incremental creation and serialization remain unchanged.
Value ordinals follow descriptor declaration order, never UUID/name sorting.
The strict descriptor boundary refuses unknown collections, malformed/trailing
child frames, duplicate/nil/aliased identities, ambiguous names, unsupported
owned children and unrepresented assets before returning a plan.

Verification: permanent generated two-profile empty/ordered/mixed tests precede
admission; replay the four retained genuine File before/staged/after oracles
against full raw schema, DBNames, all sixteen inflated SI and typed records.
The separate full public Coverage census binds existing Enum property variants.
Executor publication and whole CLI acceptance remain separate integration work;
a planner result alone does not establish runtime support on any backend.


The shared compatibility predicate chooses the rev0/rev1 value frame; the
platform label alone does not. Native85 legacy-compatibility support is not
claimed from generated controls. Violet=8 is the separately measured native85
palette entry; other unmeasured indices stay refused. See
[evidence](evidence/initial-enum-planner.md) for completed planner checks and
explicit integration gaps.
