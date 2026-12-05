# Retained physical reference-owner fields

Extend the retained direct-field membership operation to the characteristic,
account and calculation charts, business processes and tasks. These are
existing owners, not new object creation. Existing first-publication schema
builders remain the source of standard fields, keys and companion relations.

The planner binds the declared configuration family and generated reference
identity to the retained DBNames, complete descriptor graph and NamesTables.
Only unindexed direct `Attribute` members may enter or leave; the original
and staged non-attribute member collections, record properties and surviving
member records must agree exactly. Refuse unmodeled physical members (custom
sections, accounting flags, addressing fields) rather than interpreting their
slots as direct attributes. A characteristic chart's hierarchical usage
remains a typed distinction; it is not inferred from the owner's name.

Reconstruct the complete stored logical table with the same initial schema
projection, including its retained attributes in descriptor order. A
mismatch in keys, field type, membership or companion relation refuses the
transition before physical publication. Business process/task shape is
derived from the entire retained task reference domain and the process-to-task
graph; the declared inverse route-point relations must be bound exactly in
both images. Calculation chart standard subtables and displacement relation
remain part of the exact projection. Preserve the contents of unchanged
standard and retained fields through the common physical CopyValue plan.

Use the existing registry and XDTO field-membership updates and backend
publication/recovery machinery. The retained typed projection determines
the insertion point and validates the complete original schema, not a
backend-specific list of SQL column names. Native allocation exactness and
the data-bearing matrix for both platform versions still require
independent execution evidence. A successful compile alone is not parity.

The retained cross-family allocation walk is a different fact from
first-publication main-table numbering. Until that walk is measured for
these families, a stage mixing them with another changed family is refused
before planning rather than allocating numbers in guessed order. The
individual family path still uses metadata order both within its attribute
collection and across owners of the same kind.

The creation allocator is also separate; incremental object creation cannot
be mixed with these retained owner operations until its shared ordering is
proved. The registry's class table follows the first-use traversal: retiring
the last member of a class removes its binding and remaps surviving record
kind indices. A stale unrelated class preimage is refused, not silently
compacted, and a subsequent first member of another class remains admissible.

Retained independent companions (displacement and route-point relations,
including all inverse point relations for a changed Task) carry typed
read-only relation witnesses in the structural plan. They are compared with
their complete original and unchanged target logical schemas. File checks
their actual columns, indexes and index contents in the exclusive write
session; PostgreSQL checks the canonical physical definitions under the
existing full-inventory locks before and after publication; SQL Server
locks and verifies the actual companion shape in the same transaction guard
as the ordinary rebuild. These witnesses never add a table copy or a DDL
operation for the companions.

## Remaining physical member models

- User-defined tabular sections use schema-owned section wrappers and line
  length together with their VT/LineNo/Fld allocations. The existing Catalog
  and Document section plan can be reused only after exact new-family
  descriptor, registry and XDTO section-row projection. Calculation chart
  standard sections are not those user-defined VT objects.
- Task addressing attributes and account flags are distinct member classes.
  Addressing keys change the task lookup index; account flags and extra
  dimension fields change account/chart-dependent relations. They need their
  own typed dependency contract, not a direct Attribute operation.
- InformationRegister's dimensions define the key and values appear in its
  measured auxiliary slice relations. Reconstruct its complete old set with
  `information_register_entries`; a plain attribute membership edit does
  not authorize a dimension change or unchecked slice migration.
- AccumulationRegister's resource/dimension shape determines its balance or
  turnover relation and totals options. Retain the recorder domain and all
  dependent relations through the accumulation-register projection.
- AccountingRegister and CalculationRegister require the bound chart and
  recorder graph, totals/options and base/action period shape respectively.
  Their initial builders already establish the standard relation vocabulary;
  retained member edits must also establish the data transformation and
  non-reference-owner allocation ledger.

These register and custom-section operation families are not admitted by
this retained direct-field change.
