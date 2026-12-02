# Configuration-generated initial rows: storage consumer checkpoint

This is part of 6b1, not the completion of public initial enumeration support.
The metadata producer and three-backend candidate acceptance are required
separately.

The portable first plan validates the complete `InitialTableRows` groups
against all created physical definitions before returning a publication.
The existing-configuration plan does not manufacture initial rows. Both
an explicit empty group and a new relation with no group are preserved.

- **File:** render the existing native table definition, verify that cell
  columns, nullability, reference bytes and numeric precision match the
  definition, and give `Mutation::Define` the checked rows in descriptor
  order. The same private database generation contains CONFIG-family,
  schema, application table definitions, records and indexes; the existing
  writer's complete readback/backup/publication checks are retained.
- **MSSQL:** use typed reference bytes and unsigned decimal values, not
  metadata-derived SQL expressions. Insert after creating the exact
  relation/indexes. Before committing (and independently before recovery),
  acquire the table's exclusive hold lock, check the total row count, full
  typed structure and each distinct row's exact multiplicity. The empty
  first-publication case still refuses any application records; recovery
  cannot silently discard changed, extra or missing generated rows.
- **PostgreSQL:** bind bytea and exact decimal parameters while creating
  the NG relation in the existing guarded transaction, then publish and
  compare the complete typed relation and ordered multiset of actual
  values. The existing empty-table verification remains in use for all
  other new tables and structural generations. The new, first-only
  `ibcmd-postgres-seeded-first-recovery-v1` manifest records all groups;
  loading it reproduces the expected groups and exact schema from the
  original staged descriptors and physically bound platform profile.
  Recovery requires the existing complete catalog/postimage checks and
  exact generated rows before any destructive mutation. The historic
  first/publication v1/v2 formats do not acquire a seed proof by default.

Permanent tests exercise native File definition/order and rejected field or
relation drift, MSSQL insertion and transaction-held row/postimage guards,
and an opt-in actual PostgreSQL first-Enum stage with empty and nonempty
groups, rehearsal, repeat, tampered artifact, changed/missing/extra records,
then exact recovery. The latter must be run against both owned profile
databases once the metadata producer is integrated. Its compilation is not
a claim of live execution.

The initial package run had eight fixture setup failures because the new
worktree lacked the pinned fixture submodule. After checking out the exact
existing pin, `cargo test --locked -j 1 -p ibcmd-config-apply --lib` passed
269 tests (10 existing opt-in ignores). The new live test compiled without
being executed. Formatting and the physical-adapter policy guard passed
with no baseline change. The cross-worktree Clippy target reused stale
dependency metadata. A new dedicated target, pinned Rust and serial
`cargo clippy --locked -j 1 -p ibcmd-config-apply --all-targets -- -D warnings`
(dev debuginfo disabled to contain disk usage) completed successfully in
13m53s, with no baseline change. The complete three-backend acceptance
remains open.
