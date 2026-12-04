# Existing enumeration value order — #817

The measured initial Enum layout already defines the native reference bytes,
numeric ordinal, primary and ByOrder index and the ordered Registry/XDTO
projections. Retained permutation requires no DDL and no new DBNames
allocation. Reuse the existing descriptor and initial-row definitions to
derive the complete preimage and postimage, then bind the actual backend
table under the existing exclusive transaction/write session. A changed
value must move its entire existing metadata record, not regenerate its
UUID, color, name or synonym; the identity set is invariant.

The common planner proves the exact raw collection permutation, validates
the independently decoded descriptor graph and the retained relation number,
and reorders only the corresponding Registry leaf records and the complete
XDTO value block. Other Registry records/classes, other service payloads,
DBNames and DBSchema stay unchanged. The backend must compare the complete
live generated relation and its actual physical schema before editing and
verify exact rows/indexes after the atomic publication. Recovery must bind
the old generated rows, not use first-publication assumptions about emptiness.

PostgreSQL holds the existing full-inventory exclusive lock set and checks
the measured table definition plus complete generated preimage before any
publication artifact or writes. Only the numeric ordinal of each retained
reference is updated; no rows or indexes are dropped/recreated. The exact
postimage and unchanged definition are checked before commit. The retained
recovery format binds the projected transitions to the saved source and
stage, actual physical preimage and sealed postimage, and validates both
service caches against the derived projection before reverse updates. A
drifted row, definition, cache or artifact refuses before overwriting any
later work. Ordinary non-Enum recovery artifacts retain their old contract.

SQL Server consumes the same exact reason proof through the ordinary
exclusive registry/cache publisher. The retained table is locked and its
complete generated preimage, columns, indexes and permitted relation
behavior are checked before any publication write. Only the numeric order
of the proven reference/ordinal pairs is updated, with the complete
postimage checked in that transaction. For committed publication, the own
connection leaves the transaction open long enough to capture the actual
configuration postimage and original physical identities and durably seal
the inverse recovery SQL and typed journal before committing. Recovery
checks that exact database/catalog identity, complete configuration image,
and affected Enum row postimage, restores only the affected configuration
rows and ordinals, and rechecks the original state. It leaves unrelated
application rows alone; no dropping/recreating Enum tables or indexes, no
native fallback and no weakening of the S1 gate. A manifest-only request
keeps the proof without an executable inverse, like existing recovery.

Use the independent frozen initial File/SQL contracts and the existing clean
generated Enum tests for order, inverse and corrupt controls. This does not
infer the behavior of deleting an enum value with retained references, adding
values, or arbitrary mixed structural changes; these remain required follow-on
work. The same-plan implementation and exact cross-backend live acceptance
are separate from the independent native same-stage permutation evidence.
