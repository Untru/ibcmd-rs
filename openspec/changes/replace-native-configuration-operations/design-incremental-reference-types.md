# Incremental typed references from the existing metadata graph

## Evidence and objective

The independent PostgreSQL 27 and 85 four-default native cohort added a
direct reference attribute to a populated catalog. In both native outputs
the new field has type entry `R,0,0,Reference53,3`, a non-null 16-byte
reference column initialized to all zero bytes, and its XDTO object property
is the corresponding configuration Ref type. The other generated fields
and application records are retained. The actual current own candidate
refused the valid direct reference in the common S1 descriptor/field
lowerer before any PostgreSQL row-copy implementation was reached.
The retained full native before/staged/after proof has SHA-256
`51c75758ff61e477d04724c0d0b31de1bbaa4d7d3212dd0a93cd3093422c7810`.

## Design

Reuse the existing full-object entry builder's `RefTables` and the shared
XDTO `RefNames`/`reference_property` semantics instead of adding a second
reference type dictionary or interpreting backend-specific column names.
For the new S1 direct-reference path, bind the single generated reference
type identity from the actual descriptor to exactly one measured table
entry in the existing NamesTables row, the root descriptor/collection and
the generated `Ref` type of the target in the active and staged images,
and the exact DBNames and physical schema definition. A wrong category,
missing, duplicate, alias, changed or incompatible binding is an error
before publication. The existing primitive-only API and its refusal of
unknown/composite patterns remain compatible; new cases must have their
own complete native type, cache and record evidence, including creation
of the target in the same staged generation where applicable.

Apply the single common typed field entry and XDTO property, through the
existing structural plan and backend-specific `EmptyReference` default.
No SQL-only metadata rule, named-application exception, arbitrary document
size cutoff, extra dependency or fallback to a platform executable.
The 27/85 same-table and cross-object generated cases must preserve
unrelated rows, storage widths/indexes, old source/restore behavior and the
existing tested layout for every primitive operation. Reference target
resolution may not silently fall back to an unknown type.

## Verification

Start with the generated public File stage reproducing the real direct
reference failure and the native four-default PostgreSQL cohort.
Then compare schema and all changed service payloads to native wire and
exercise all three own storage executors on disposable databases. Check
current reference values/other columns, zero default, repeat, backup or
recovery, and physical drift before any write. No full-type or composite
support claim follows from only the measured direct-reference case.
