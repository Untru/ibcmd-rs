# Retained Node relation preimage (#817)

The non-distributed ExchangePlan exception must not infer a valid physical
allocation from the presence of the descriptor's UUID in DBNames. The
independent review reproduced this failure on `7d439c203` with a compact
retained CommonForm membership stage and one ordinary ExchangePlan. The
original valid stage bound successfully. Changing only the Node number to
the next unused positive number and advancing the DBNames header (the owner
UUID, kind, published schema, NamesTables and stage were unchanged) produced:

```text
stale positive Node number 53 -> 57 (owner UUID unchanged) was admitted
test result: FAILED. 0 passed; 1 failed
```

Command: `cargo test --locked -p ibcmd-config-apply --lib
root_leaf_lifecycle_refuses_stale_node_number -- --nocapture`. The test-only
change was made on the independently reviewed checkout of the failing
revision; its exact mutation is retained in the expanded permanent
regression `root_leaf_lifecycle_with_non_distributed_nodes_requires_physical_absence`.

## Bound admission

- The complete non-distributed owner census and the existing main DBNames
  allocation book must agree on UUIDs and unique positive numbers. The
  number must be within the book's monotonic header. The full NamesTables
  cache must independently agree on the UUID-to-number and logical Node
  table name mapping; the same set of numbers assigned to different owners
  is not equivalent evidence.
- The published DBSchema must contain exactly the declared numbered Node
  main relations, with matching name, number, object-table type, and owner
  shape. Their declared subtables must have the corresponding owner and
  subtable type. Only their identities are read: unrelated fields/indexes and
  Node payloads are not reconstructed or changed.
- The physical backend inventory is an additional precondition, not inferred
  from DBNames or DBSchema. File binds the actual tables of the held write
  session; PostgreSQL binds the retained inventory from its locked physical
  context. SQL Server selects the numbered Node namespace from `sys.tables`
  for the `dbo` schema before binding and emits exact count/name checks
  before and after acquiring held exclusive locks on the observed relations.
  The same source snapshot and schema bytes remain independently guarded.
  Matching of physical relation names is case-insensitive; ambiguous case
  aliases, missing/extra main relations and missing declared subtables refuse.
- Absence of both configuration registration relations is still an
  independent backend precondition for the non-distributed Node exception.
  No new Node or registration relation, allocation or record is synthesized.
  The established no-Node ordinary copy routes retain their existing scope;
  true structural lifecycles also bind the empty inventory when the backend
  has supplied it.

## Verification

The first corrected narrow synthetic test passed on both exact profiles,
with CommonForm/CommonModule forward and reverse membership; two distinct
ExchangePlan owners (one with a declared tabular section), distributed
rejection, wrong-positive and swapped owner numbers, missing/extra physical
inventory, case-insensitive names, and absent/false registration witnesses.
The fixture's DBNames/NamesTables mutations leave the independent original
published schema and physical relation observation unchanged.

The complete targeted registry suite, including the independently corrected
wide owned-Template and root-leaf planners, passed 22/22:

```text
cargo test --locked -j 3 -p ibcmd-config-apply --lib existing_registry_leaf:: -- --nocapture
```

The final regression includes separately challenged NamesTables owner
allocations, wrong logical Node relation number/type, omission of the
declared subtable, and portable planning with the original physical witness
against a stale DBNames allocation. SQL Server guard assertions check the
pre-/post-lock census and the individual locks for all three relations.

Actual File CLI regressions also passed 2/2 (both exact profiles inside
each test):

```text
cargo test --locked -j 3 -p ibcmd-rs --test integration existing_file_common_form_lifecycle --no-default-features -- --nocapture
```

The Node composition now contains two distinct populated ordinary Node
relations. The test matches their exact names to the DBNames allocations,
then verifies unchanged DBNames and NamesTables in each of the twenty
publication stages, along with the complete unrelated physical table and
record census, exact exported XML, empty stage and unchanged repeat apply.
The other test retains the existing Node-free path on both profiles. The
test-owned disposable bases are removed by their guards.

The physical-adapter policy guard passed without a baseline change. No live
SQL or native oracle was run as part of this increment. Formatting and
`git diff --check` passed. The broad integrated check and release gate
remain with the integrated branch.
