# PostgreSQL typed schema rendering — #817

This is evidence for the PostgreSQL schema renderer, not acceptance of the
complete PostgreSQL apply. Snapshot locking, service-cache generation,
application-data migration and the command route remain integration work.

The original measurements below belong to historical commit
`ed7634e4d6947212c70324d03cc55c1fd867f860`. The recovered #861 increment
reuses its renderer, reference inputs and tests; the new verification is
recorded separately at the end. No platform or database process was
invoked to recover the change.

## Logical types before backend lowering

The old model lowered `L` and `B(1)` to the same `Binary(1)`. A failing-first
unit test observed `left: Binary(1), right: Binary(1)` where these storage
roles must remain distinct. PostgreSQL uses `boolean` for the first and
`bytea` for the second. Typed references and the implicit tabular-section
key also retain their roles: the native PostgreSQL DDL gives them different
storage preferences from raw fixed binary fields. SQL Server continues to
render the same binary widths and uses the existing physical type matcher.

The new renderer takes the target server's `max_identifier_length`; it does
not silently truncate names. It renders table/index/sequence statements and
typed default values directly from the storage model. It quotes identifiers
and data independently, rejects invalid models before returning a script,
and publishes an NG table by renaming its separately declared indexes while
retaining the native generation name of its primary-key constraint.

## Committed native reference

The unit comparator reads the existing synthetic empty-infobase pair:

- `docs/apply/evidence/native-create-8.3.27/DBSchema.txt`
- `docs/apply/evidence/native-create-8.3.27/ddl-postgres.sql`

All **52 physical tables** (49 top-level schema entries and three tabular
sections), **284 columns** and **52 secondary indexes** match the recorded
types, modifiers, defaults, nullability, fixed-binary storage, index keys,
uniqueness and clustering preferences. Four inline primary keys and two
identity sequences are also checked.

On a disposable PostgreSQL **18.1-2.1C** cluster, the recorded native DDL
and the renderer's output were executed in separate databases. Comparison
of `pg_attribute`, `pg_attrdef`, `pg_index`, `pg_get_indexdef` and
`pg_sequences` gave exact equality:

| Snapshot | Entries | SHA-256 on both sides |
|---|---:|---|
| Columns, including type/modifier/nullability/storage/default | 284 | `2b699583f21b66d05187060c4be558e055f6e69a30a45bfa1a49ba37803a8eb6` |
| Indexes, including four primary keys | 56 | `1923ac83bbc11d18191e18cfb3cba4a913813de47866d4c9c141ba780df22faa` |
| Identity sequences | 2 | `6a80470d429eea474f8b789807e1bae32ff4bfbffbd301bab3d012b61f4441df` |

The candidate DDL execution uses no platform executable. The committed
native DDL is a reference input, not a runtime dependency of the renderer.

## Fresh two-platform schema oracle

Input: the unchanged synthetic source under
`tests/fixtures/native-evidence/8.3.27.2214/form-usual-group-options/seed-plain`.
Native `create`, XML import and exclusive apply ran separately on
**8.3.27.2214** and **8.5.1.1150**, using a disposable PostgreSQL 18.1-2.1C
cluster with Windows locale `Russian_Russia.1251`. Every native process had
its own data directory. The apply used `--force --dynamic=disable`.

Both native results had Config 19, ConfigSave 0, Params 25, Files 4, and the
same DBSchema SHA-256:
`ef4b78db9b480775b901123287e88e41ebfdc8e3165ebec0a7733d5947488d11`.

Rendering that schema, creating new tables through an NG generation and
publishing them gave exact catalog equality with native 8.3.27:

| Snapshot | Entries | SHA-256 on both sides |
|---|---:|---|
| Columns | 298 | `c80c41ba45380e623717084007d1b80bda74df7d337479cecd3f8d279eb22841` |
| Indexes, including six primary keys | 64 | `ac5420713d6434a0d4de2ecc94ba54c854af3b1c9f15aa84324fa6770305b428` |
| Identity sequences | 2 | `6a80470d429eea474f8b789807e1bae32ff4bfbffbd301bab3d012b61f4441df` |

The fresh native 8.5 result initially differed in the physical `attstorage`
flag of eight fixed-size reference/key columns only: PLAIN versus EXTENDED.
A second fresh native 8.5 database from the same source and command differed
from the first in those same eight flags and matched the renderer exactly
with the hashes above. Thus the observation does not justify an object-name
or platform-specific exception. Types, modifiers, values, defaults,
nullability and indexes did not differ between the native repeats. This
measurement does not establish a universal bytea storage-preference rule
for every 8.5 database or an application-data migration policy.

The candidate inspection example can reproduce schema rendering with:

```text
cargo run --locked -p ibcmd-restructure --example postgres_schema -- <after-DBSchema> <server-max-identifier-length> [before-DBSchema]
```

The optional prior schema is an inspection aid for newly created tables;
the example refuses changes to existing physical tables. It is not an apply
command and is not used as the production executor.

## Local verification

- `cargo test --locked -p ibcmd-restructure --all-targets`: **20 passed**.
- `cargo test --locked -p ibcmd-restructure-engine --lib`: **160 passed**,
  including the existing native MSSQL DDL/data/default/schema regressions.
- `cargo clippy --locked -p ibcmd-restructure -p ibcmd-restructure-engine --all-targets -- -D warnings`: passed.
- `tools/validate-physical-adapter-policy.ps1`: passed, baseline unchanged.
- strict OpenSpec validation of this change: passed.
- No dependency, vendor, fixture submodule, mandatory check or corpus
  baseline changed. The full integrated `cargo xtask ci` and independent
  review are required before the parent PR leaves draft.

Private command logs, catalog snapshots and comparison manifests are kept
with the #817 laboratory receipts. No application source tree, native
infobase or machine-specific target path is added to the repository.

## Scoped recovery verification (#861)

Base: `a4b050898744f43ff334b13a46432b1ce043a955` (tree
`e370e8b2fcee1e068452c3376cd316fa340595da`). Recover only the delta of
`ed7634e4d`; no File schema/storage work or other historical increments.
The only textual conflict was the already-correct composite discriminator
default in the MSSQL planner. Its `0x01` rule is preserved alongside the
new role-specific defaults.

Two existing MSSQL physical-width checks also need to use the new
`mssql_storage_type` conversion: data-separation use flags in the root
extension route and populated predefined-state companions in the engine.
Both continue to require the same non-null `binary(1)` storage as before;
their logical source type remains available to the PostgreSQL renderer.
The measured constant record key is explicitly `B(1)` and is unchanged.

Failing-first checks (no new skips):

| Test command, with `--locked --offline` | Failure before correction |
| --- | --- |
| `cargo test -p ibcmd-restructure --lib a_boolean_keeps_its_identity_before_backend_lowering -- --test-threads=1` | 0 passed, 1 failed on exact base with the historical test only: both values were `Binary(1)`. |
| `cargo test -p ibcmd-rs --lib service_context_is_copied_and_guarded_without_nullable_default_guesses --no-default-features -- --test-threads=1` | 0 passed, 1 failed after historical renderer recovery: `unmodeled extension data-separation use flag`. |
| `cargo test -p ibcmd-restructure-engine --lib populated_predefined_state_retains_the_mssql_physical_flag_type -- --test-threads=1` | 0 passed, 1 failed before companion guard correction: `unsupported predefined-data companion table RefSInf4877`. |

The added companion test uses the existing case-a2 fixture and a minimal
synthetic populated state table. It proves both `L` and `B(1)` continue
to copy the same physical flag field on SQL Server, without establishing
new metadata-transition admission or relying on the full case-h lab data.

Current scoped checks:

| Gate | Result |
| --- | --- |
| `cargo test --locked --offline -p ibcmd-restructure --all-targets -- --test-threads=1` | 38 passed, 0 failed, including the exact saved 52-table PostgreSQL structure comparator and existing MSSQL extension DDL tests; the inspection example compiles. |
| `cargo test --locked --offline -p ibcmd-restructure-engine --lib -- --test-threads=1` | 164 passed, 0 failed, 3 existing ignored. |
| `cargo test --locked --offline -p ibcmd-rs --lib service_context_is_copied_and_guarded_without_nullable_default_guesses --no-default-features -- --test-threads=1` | 1 passed, 0 failed; root library and its dependencies compile with the new exhaustive enum matches. |
| `cargo fmt --all --check` | pass |
| `tools/validate-physical-adapter-policy.ps1` | pass, baseline unchanged |
| `git diff --cached --check` | pass |

The external snapshot store for the broad restructuring corpus was not
present; the tests that return early without that store are not fresh
native comparisons. No new native evidence or SQL database is produced
here. The historical catalog counts and hashes above describe the original
lab measurements, not a fresh live run. No fixture submodule or dependency
change is needed. Full integrated CI, independent review and PostgreSQL
transaction/executor acceptance remain separate gates.

## Independent review correction (#861)

Base `e87eafa9c443b3a4c50ed54eaaf074651d076cfc`. The relation namespace
validated during creation of a table generation is also the starting
namespace for its publication. PostgreSQL shares names across tables,
indexes and sequences within a schema (see the official
[CREATE TABLE](https://www.postgresql.org/docs/16/sql-createtable.html) and
[CREATE INDEX](https://www.postgresql.org/docs/16/sql-createindex.html)
references). The renderer now checks every rename in statement order,
retaining the primary-key index and owned-sequence names. This catches
final-name conflicts even when all the suffixed creation names were
distinct. An earlier rename may free a name for a later operation; the
renderer does not reject those legal transitions. Names of unrelated
database objects are outside a single table model and must be checked by
the transaction executor.

Bounded `mchar` and `mvarchar` columns now reject lengths exceeding the
signed 32-bit integer modifier representation. PostgreSQL's integer
type-modifier parser converts input with `pg_strtoint32` (see
[`ArrayGetIntegerTypmods`](https://doxygen.postgresql.org/arrayutils_8c_source.html))
and its parser stores the result as `int32` (see
[`typenameTypeMod`](https://doxygen.postgresql.org/parse__type_8c_source.html)).
The check is on the declared bounded type, not a new arbitrary size limit
for user data. Unbounded `mvarchar`, bytea and SQL Server rendering are
unchanged. It does not infer an extension-specific smaller maximum.

Failing-first with only the new tests applied:

```text
cargo test --locked --offline -p ibcmd-restructure --lib postgres::tests::review_ -- --test-threads=1
```

RED: 1 passed, 6 failed. The positive vacated-name transition passed;
the existing renderer accepted each of four colliding rename scenarios
(retained primary-key index, retained owned sequence, a table target
occupied by an NG index, and an early index target occupied by a later NG
index) and accepted out-of-range fixed/variable string modifiers.

After correction, `cargo test --locked --offline -p ibcmd-restructure
--all-targets -- --test-threads=1` passed **46 tests, 0 failures, 0 ignored**,
including eight review tests and the unchanged committed 52-table PostgreSQL
structure comparison. The inspection example also compiles. The tests
exercise both legal vacated-name orders and retain the original successful
table/index rename sequence with unconflicted primary key and sequence.
`cargo clippy --locked --offline -p ibcmd-restructure --all-targets -- -D warnings`,
`cargo fmt --all --check`, the unchanged physical-adapter policy and
`git diff --cached --check` all passed.
No SQL process, native tools, dependency changes or fresh native claim.
