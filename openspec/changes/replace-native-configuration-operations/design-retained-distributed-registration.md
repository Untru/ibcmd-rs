# Retained distributed configuration registration

The current-node-only proof establishes a genuine no-op for empty registration
relations. A remote node or populated register is not a no-op. Bind the
configuration's retained ExchangePlan descriptors and their DBNames/NamesTables
and physical `_Node` allocations before selecting any registration row. The
configuration publication must also retain its independently proven service,
registry, extension and data decision.

## Shared decision

Use the existing measured registration semantics in `docs/apply/own-apply.md`
(not new application-specific cases): a staged or removed storage name affects
the object UUID that owns it or the object whose historical list names it.
Retain the existing object-registration identities and reset affected message
numbers, including any pre-existing current-node row. Do not create a new row
for the current node. Enumerate eligible remote nodes from complete held
Node relations, not merely distinct nodes already represented in the register.
Preserve old file-list order and keys; add only an introduced/dropped physical
body name or the sorted captured body list for a newly inserted pair. A typed
new descriptor needs registration as part of its admitted membership decision.
Do not infer an arbitrary undocumented owner from a filename resemblance.

The exact two relation definitions and all row identities are part of the
preimage. Reject missing node identities, duplicate node/object pairs,
orphan file entries, ambiguous current nodes, marked-node eligibility and
sparse/invalid keys that cannot be advanced without overflow. Never treat
unknown registration state as absent. Preserve nonparticipating plan relations
and unrelated historical registrations, including rows for previously removed
objects.

## Executors and recovery

Carry the typed row transition with the source-bound configuration plan.
File must replace both registration row sets inside the existing atomic 1CD
mutation, preserving the backup. PostgreSQL must execute the same preimage and
postimage under the held relation locks and carry the rows in its protected
recovery artifact. MSSQL must bind the same cohort in its SQL transaction and
retain the existing recovery protection for the registration relations. Avoid
duplicating the legacy registration writer for a stage that already has a
complete typed registration plan. Recheck physical definitions and complete
postimage before success. A stale plan or incomplete recovery artifact cannot
write.

Use small generated fixtures on the exact 8.3.27 and 8.5.1 builds; compare
cached historical measurements without invoking the native configuration tool.
Admission and postconditions are independent of installed platform binaries.
