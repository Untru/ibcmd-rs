# Retained field retirement and delayed DBNames reuse

## Objective

Complete the inverse of the retained direct-field addition: remove an own
field from a populated retained owner without disturbing the other fields,
data, references or derived caches. The common structural executor already
represents field removal for Catalog and Document. The exact 1529 admission
and the ordinary ExchangePlan descriptor/registration proof currently admit
additions only.

## Evidence and transition order

The frozen two-Catalog File observations in
[exact 1529 Catalog allocation](evidence/existing-mssql-851529-catalog-20261203.md)
establish the relevant lifetime of a field number. In the virgin 1529 case,
the observed successive additions are 55, 56, 58, with maximum 58. Removing
the first field leaves its DBNames entry in place. The next measured
addition allocates 59, not 55, and only after allocation evicts the retired
Fld55 entry. A subsequent addition can use 55 while the header stays 59.
This order must not be implemented as clearing all absent entries before
allocating names. The 27 append-only policy continues to preserve retired
entries and allocate above the maximum.

## Design and additional proof obligations

- Bind the complete active descriptor, DBNames and DBSchema/physical field
  census before changing any name. Distinguish an active direct-field
  allocation from a name-only historical Fld entry whose field and metadata
  identity are both absent. Never treat a missing binding for a live field,
  a conflicting allocation or an unproved table/subtable as historical.
- For the exact ordinary retained-field transition, partition the initial
  ledger into live entries and previously retired names. Every initial name
  remains occupied during allocation. The field retired by this operation
  must remain in the published ledger; remove only the eligible previously
  retired entries after the measured subsequent allocation, not before it.
  Preserve the global header and all unrelated entries. Do not infer the
  broader no-addition or same-UUID reintroduction policy from the measured
  two-Catalog sequence alone. In particular, evicting a historical maximum
  while allocating into a lower vacancy must not publish unsupported new
  trailing header slack; preserve the already-proved chart reservations
  only. The general native lifetime of an upper-tail retirement remains an
  open measurement and implementation obligation.
- Pass all newly allocated and previously retired numbers to the executor,
  even if the latter remain in DBNames on a deletion-only publication;
  also pass the retiring number-to-owner binding. Check the actual physical table
  column inventory, not just the logical DBSchema. Decode the exact decimal
  `_Fld` number before any type-specific suffix (so `Fld55` cannot be
  confused with `Fld550`). File checks its held descriptor; PostgreSQL reads
  the locked physical relation catalog; both SQL Server renderers assert
  vacancy and ownership before rebuilding. Any conflict must refuse
  publication. An explicit exact-profile deletion retains that policy on
  all backend paths, and the direct Document/Node removal requires typed
  old-field resolution and a complete staged deleted census on both profiles.
  SQL Server additionally compares the complete retiring owner's physical
  source-column signatures (including types, nullability, identity and
  computed state), independently of creation order, in both renderers before
  any new generation is created. Postimage checks alone would not detect a
  missing, mistyped or substituted column that is about to be dropped.
- Independently bind both retained owner descriptors. For a registration-free
  ExchangePlan, compare the exact unchanged owner shape and ordered byte
  representation of every retained member, permitting only the proven
  direct field membership transition. No change to Node identity, other
  member collections or registration relations is implied.
- Require the semantic reason, removed field identity, deleted-list flag
  and physical column/table to agree. Remove the object's own XDTO and
  registry member, not unrelated property/identity records. Reuse the
  existing typed rebuild, rows and index mapping: removed values must not
  be confused with the empty default of a subsequently allocated field.
- Prove a populated deletion, repeat and recovery on all three backends and
  both selected builds. Prove a full multi-apply delayed-reuse sequence for
  1529 and a corresponding 27 append-only sequence, plus refusal of a live
  field whose ledger was forged and an unmatched deletion. Test the actual
  source and database/caches, not only a planner's chosen number.

The existing owner addition and reference graph evidence remains applicable
as an entry condition, not a substitute for the inverse acceptance.
