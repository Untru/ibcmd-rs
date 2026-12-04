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

Use the independent frozen initial File/SQL contracts and the existing clean
generated Enum tests for order, inverse and corrupt controls. This does not
infer the behavior of deleting an enum value with retained references, adding
values, or arbitrary mixed structural changes; these remain required follow-on
work. The same-plan implementation and exact cross-backend live acceptance
are separate from the independent native same-stage permutation evidence.
