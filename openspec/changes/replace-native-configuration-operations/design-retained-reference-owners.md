# Retained reference-owner field transitions

## Objective

The direct-reference plan currently binds a complete target graph, but only
Catalog and Document can be structural owners; the explicit 8.5.1.1529
numbering and SQL admission route is more narrowly limited to Catalogs.
The same initial physical builders already understand Document fields and
ordinary ExchangePlan own fields and Node records. Extend the shared retained
plan instead of introducing an independent SQL-specific compiler.

## Design

- Bind the changed owner to the concrete root collection and schema-owned
  descriptor/member layout. Retain the complete descriptor envelope and all
  other collections; reject a mixed property, member reorder, unknown body
  change or metadata identity alias rather than inferring its service effect.
- For the initial retained ExchangePlan owner scope, require the exact
  ordinary non-distributed owner and an unchanged registration identity,
  with a locked physical absence of configuration registration relations.
  Allow an own, unindexed direct attribute addition, with the main Node
  schema and old fields checked against the initial typed Node model and
  every existing node record mapped by the common table rebuild. Do not
  reseed the own node, change its identity or discard an unrelated row.
- Reuse the existing generic field type lowering, data-copy/default model,
  cache property and registry updates, shared DBNames ledger and profile
  numbering for both owners. Use the actual metadata root ordering and
  exact per-owner allocation/field binding for composed owner changes.
- The 1529 admission must recognize the proved typed operation, not a new
  backend alias. Preserve unrelated descriptors, tables, rows, indexes and
  service state. Full source export, repeat, actual recovery, and refusal
  without publication must be proved on File, SQL Server and PostgreSQL on
  both exact builds. This is one step toward the complete owner lifecycle;
  owner membership/deletion, other properties, arbitrary mixed stages and
  other field families retain their independent acceptance requirements.

The native initial ExchangePlan member, generated-schema and cache evidence
is documented in [initial ExchangePlans](evidence/initial-exchange-plans-20261203.md).
The measured global name allocation and direct-reference lowering are in
[the retained reference matrix](evidence/retained-direct-reference-families-20261205.md).
No new native platform invocation is required by the candidate.
