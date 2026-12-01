# PostgreSQL typed schema rendering — #817

This is evidence for the PostgreSQL schema renderer, not acceptance of the
complete PostgreSQL apply. Snapshot locking, service-cache generation,
application-data migration and the command route remain integration work.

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
