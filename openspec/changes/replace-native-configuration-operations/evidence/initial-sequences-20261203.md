# Initial Sequence publication (3 December 2026)

Scope: first application of Sequence owners, their dimensions, recorder
references, boundary relations, shared attributes, and record-set modules.
This is a component checkpoint of #817, not a full configuration or incremental
schema-change acceptance claim.

## Independent reference and candidate results

Both 8.3.27.2214 and 8.5.1.1529 native controls were created from public
coverage fixtures. The native tool produced the reference stage and independent
applied image; it did not run inside the candidate. The read-only planner
preflights and own File apply harnesses were executed with an empty PATH.

| Evidence | Result |
| --- | --- |
| Valid native controls | 22, including a native malformed versions count on 8.3.27 |
| Exact independently replayed native stages | 21/22 (336/336 inflated SI rows, DBNames, DBSchema, CONFIG promotion, planned table inventory) |
| Actual own File apply on exact accepted stages | 21/21, 215 created relation comparisons including 90 Sequence relations; initially empty Sequence relations, backup and stable no-op repeat |
| Independent native XML export from those own applied File databases | 992/992 files, including ConfigDumpInfo.xml, no missing/extra/changed |
| Real PostgreSQL and MSSQL apply/repeat/recovery contracts | 4/4, both profiles; actual empty main and boundary relations, index counts and uniqueness, stale recovery refusal and exact restore |
| Closed bootstrap tests | 124/124, including invalid document list, mapped type, foreign and duplicate mapping, unindexable dimension and shared field, missing/invalid module inventory and unknown suffix |

The positive cases cover plain, multiple and reversed recorder lists,
one/two dimensions, multiple sequences, shared fields, declared types,
composed schemas and collision-sized native cache ordering. Native rejects
empty document lists and incompatible mapped attribute type on each profile.
The exact raw 8.3.27 stage with a record-set module claims the wrong number
of version pairs; the strict candidate refuses this malformed inventory.
The equivalent 8.5 stage passes without normalization. No parser count
relaxation, metadata-specific special case, or fallback was added.

For the refused 8.3.27 native stage, a separate normalized native XML export
was imported by our existing own CLI (pinned initializer/import binary
1409e0fc9) into its own disposable File base. The original hand-generated
source lacked two descriptor defaults; the actual native export supplies them.
The own canonical stage passed the full current planner and actual own apply:
16/16 SI, DBNames and complete physical relation inventory, exact promotion
of its own stage, backup and no-op repeat. Native export of the candidate
published image succeeded: 45/46 files equal, the only difference was
ConfigDumpInfo.xml (independently generated version map). The complete DBSchema
row was not byte-identical: 49 pre-existing empty-base system table numbering
fields differ, but every named physical relation definition is equal, and
newly created Sequence schema entries have no differences. This supplementary
case is not included in the exact 21-stage count.

SQL staging is explicitly distinguished from apply: PostgreSQL used native
import on an own empty base; MSSQL used a hash-verified synthetic copy of
native File CONFIGSAVE. All apply, repeat, and guarded recovery operations
used our own executors. These are not full own XML/CF-to-SQL matrix results.

## Sealed local evidence

Private bases and the complete raw artifacts stay in the disposable lab.
The immutable readback manifest SHA-256 is
`8487e58fdeed2c424205f2c5d292d5514c57b9ed3ac1097cb62c42322d093c54`.
The four SQL contract manifest SHA-256 values (27 PG, 27 MSSQL, 85 PG,
85 MSSQL) are respectively
`89af37098f6e5c548eaaf1399dcf58c067db9f80898661f8f8d96794c5937f69`,
`a83f7bb46487f6d1d5b78403f75f8670d4b58810ec0bb892835b2bda7d5ebfe5`,
`d098b29d062069f1ec661b3f4eff18d69e8af6265b58d5527b5230018341b164`,
`b18d683481bc92291f1955cb0b20c47dc04c550927922806ea1a7f077ed2a00e`.

The narrow policy baseline change contains a zero-occurrence record for the
new component and four measured XDTO writer occurrences only. The independent
review identified missing indexability validation, fixed by sharing the
existing physical key validator and adding targeted negative tests. Final
production replay reproduces each of the 22 original reports byte for byte.

## Remaining boundaries

Sequence RegisterRecords and RegisterRecordsMap still require the underlying
register families' verified physical effects. Unknown bodies and references
remain closed. Four immutable full Coverage-stage preflights now reach
DocumentJournal rather than Sequence, proving forward progress, not full
admission. The full backend × platform × import/load/apply/export/reapply
matrix and locale/size/incremental gates remain open.
