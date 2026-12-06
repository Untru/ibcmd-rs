# Own PostgreSQL empty-table structural publication

This increment consumes the complete shared S1 table plan for supported empty
application tables. It does not implement populated migration or make the
remaining #817 acceptance criteria complete. Configuration decisions, schema,
DBNames, cache lifecycle/header rules and publication rows remain owned by the
shared planner; this adapter does not translate MSSQL SQL.

## Execution and restoration

The adapter locks the complete discovered physical inventory before reading
the source. Every affected existing table must contain zero actual records.
Typed old/new definitions come from DBSchema; declared indexes use the shared
lossless projection before backend rendering. Every planned table operation
must be consumed. Unrepresented table removal and mixed bootstrap/structural
plans refuse before publication.

Before replacement, a disposable typed witness in the same transaction must
match the original catalog shape. This checks owner/ACL/options, column types,
typmods/defaults/collations/compression, complete index keys/opclasses/order and
constraint properties. Rules, triggers, extended statistics, owned sequences,
TOAST properties, inheritance, publication membership and other represented
extras cannot silently disappear. Unrepresented behavior refuses. Identity
state remains refused in this empty-table increment.

Actual old storage policies and constraint/index names are retained separately.
Restoration uses only typed DDL and safely quoted captured names, then compares
all catalog facts again. `pg_get_indexdef` and `pg_get_constraintdef` are equality
witnesses, never SQL to execute. These distinctions follow PostgreSQL's primary
catalog contracts: [pg_attribute](https://www.postgresql.org/docs/18/catalog-pg-attribute.html),
[pg_index](https://www.postgresql.org/docs/18/catalog-pg-index.html),
[pg_class](https://www.postgresql.org/docs/18/catalog-pg-class.html),
[pg_constraint](https://www.postgresql.org/docs/18/catalog-pg-constraint.html),
[pg_type](https://www.postgresql.org/docs/18/catalog-pg-type.html),
[pg_description](https://www.postgresql.org/docs/18/catalog-pg-description.html),
[pg_seclabel](https://www.postgresql.org/docs/18/catalog-pg-seclabel.html) and
[ALTER TABLE](https://www.postgresql.org/docs/18/sql-altertable.html).

Recovery v2 has an optional source-bound structural preimage and a complete
structural physical postimage. Original configuration/service rows, part headers
and PostgreSQL timestamp representations remain exact. Before dropping any
current table, recovery requires unchanged full configuration/schema/catalog
and data postimages, zero affected records and a reproducible typed old shape.
The previous first/body recovery formats retain their existing behavior.

`postgres-config-recover <artifact> --db-server <endpoint> --db-name <owned DB>`
is an explicit own command. It resolves existing settings/password sources and
calls the same guarded public adapter. It reports no credentials and runs no
native command.

## Completed checks

The retained authentic native PostgreSQL references were created earlier from
the repository's synthetic
`tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain`.
Only owned clones were modified. Both 8.3.27.2214 and 8.5.1.1150 used a genuine
canonical compiler stage adding a string attribute to an existing catalog
which already had a native attribute/cache. No SI registry was fabricated and
no new native process ran. Every candidate process ran with empty PATH.

- Both profiles passed the public adapter matrix: occupied source refusal;
  comment, fillfactor, descending-key and rule extras refusal; a real late SQL
  failure after DDL; rehearsal; apply/repeat; new affected records, unrelated
  data drift and catalog drift preventing recovery; a real mid-recovery network
  disconnect; exact final physical definitions, storage policies, configuration
  and unrelated case-distinct relation/data restoration.
- Both profiles passed the public CLI load/apply/export/save/repeat/recover
  cycle. All 19 XML files matched the own saved CF export byte for byte,
  including ConfigDumpInfo.xml. Whole-database `pg_dump` DDL and all INSERT
  row multisets matched the original after recovery. Physical row order is
  excluded from that comparison; no rows are deduplicated or omitted.
- CLI recovery rejects corrupt packs and unrelated data drift. Its actual
  database identity and mid-write interruption checks are recorded in the
  immutable local manifest.
- The package has 270 passing ordinary tests and six opt-in tests excluded
  from its ordinary run. Targeted live cases were run explicitly. Focused
  root CLI parsing/error tests and crate clippy with warnings denied passed.
- A clean-room projection test retains an ordered unique 18-column declared
  index, while asserting the legacy MSSQL projection still has its old
  16-column/uniqueness lowering. This is not a claim of native 1C PostgreSQL
  parity for indexes wider than 16 keys.
- The policy baseline preserves all 358 previous file records and adds only
  the reviewed empty module and catalog module registrations. The latter's
  16 count-one occurrences are closed PostgreSQL storage/constraint vocabulary
  and controlled internal index roles, not application-name heuristics.

## Explicit remaining scope

Populated defaults, date cells and row-version behavior are not inferred from
File or MSSQL. Structural removal/creation families and physical extras not
admitted by the shared model remain refused or require further evidence.

The additional widening, index-change and attribute-removal source variants
were attempted on both profiles. Four widening/index strict `cf load --base`
operations refused their Catalog XML round-trip; the two removals instead
named the affected ListForm body XML. The removal source still referenced
the deleted SortKey field, so its DataPath exported with an explicit unresolved
`~` marker. That is a correct strict refusal of inconsistent edited context,
not evidence of a lost structural removal operation. A coherent removal
fixture is needed before backend measurement. All refused before any target database
was created, even after a canonical base-free compile/export of the catalog. The original
and canonical source, commands and refusal reports are retained separately.
These are unresolved input-path cases; no source-verification guard was
weakened, no raw descriptor overlay was substituted, and those user scenarios
are not counted as completed by this increment.

The local immutable evidence manifest binds the binary SHA-256, the shared
planner base, every changed production/test source and the exact command logs.
The candidate was built from the disclosed staged change over that base; this
branch predates the parent's separate compile-time build-info command.

## Annotation-loss follow-up

A fresh owned clone confirmed that automatically dropped comments on the
table's composite type and primary-key constraint were initially admitted and
lost. The regression test was observed red for the admitted type annotation.
The strict witness now also binds the row and array composite types' owner,
ACL, comments and security labels, and each constraint's comments/security
labels. Such unrepresented annotations refuse before replacement. This adds
no executable catalog SQL and changes no configuration or populated-data
semantics. The follow-up has its own focused validation in the manifest; the
preceding checkpoint's full root integration has 527 passing and three
ignored tests.
