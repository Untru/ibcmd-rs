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

The initial NamesTables/descriptor/XDTO/physical-schema builders already
represent more reference families than Catalog and Document. Extend the
retained direct-reference binding from their shared typed vocabulary:
prove the generated Ref type/value pair belongs to the main table entry,
and require the same declared XDTO reference type and exact physical
identity. In particular a BusinessProcess legitimately has its primary
table and separate RoutePointRef table sharing the owner UUID; do not
collapse that pair into a single record or accept unrelated aliases. Bind
the secondary entry to its schema-owned category, table kind and exact
active/effective generated identities and DBNames allocation. Retain the
full uniqueness, physical schema and complete descriptor graph checks for
every family, including absence of a readable binding for non-reference
objects such as document journals. No metadata-family-specific backend
default or table migration is needed for the shared empty reference.

ConfigSave is a sparse overlay on Config. Read the entire active bare-UUID
descriptor inventory and all contiguous parts of each descriptor (not only
the changed descriptors or the first row part). Bind the staged descriptor
census to its actual file names, then overlay those rows on the retained
graph; reject missing or duplicate parts and ambiguous descriptor identities.
This preserves retained root/target identity when the stage does not replace
their rows, including large multi-part metadata, without treating an explicit
but unreadable staged descriptor as unchanged.

For the explicit 8.5.1.1529 build, keep the independently observed global
lowest-free-name policy; a direct reference adds the same `Fld` allocation
kind as an ordinary string. Extend its ledger proof to the retained primary
reference families and the process-point companion. Bind every retained
main table and direct field to its active descriptor identity, owner and
physical schema, checking all occupied table/field numbers. The first-load
builder's native chart reservations after the Consts entry are known from
the exact active root census; they are not arbitrary gap/header slack.
Unclassified, stale or conflicting allocations and an unproved trailing
gap continue to refuse before publication. The numbering decision does
not use an 8.3 or 8.5.1.1150 release alias and never erases an occupied
historical entry to manufacture a free name.

Ordinary non-distributed ExchangePlans may allocate Node relations without
configuration change-registration relations. Such retained owners must
not block an otherwise proved structural update merely because DBNames
contains a Node number. Reuse the closed, source-bound retained ExchangePlan
descriptor census and the backend's locked exact physical node namespace,
requiring actual absence of configuration registration tables. This does
not admit a changed ExchangePlan or distributed registration write.

## Verification

Start with the generated public File stage reproducing the real direct
reference failure and the native four-default PostgreSQL cohort.
Then compare schema and all changed service payloads to native wire and
exercise all three own storage executors on disposable databases. Check
current reference values/other columns, zero default, repeat, backup or
recovery, and physical drift before any write. No full-type or composite
support claim follows from only the measured direct-reference case.
