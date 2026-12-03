# Existing ordinary registry-only membership publication (2026-12-04)

The shared root registry writer previously projected whole-class additions
and removals from independent native controls but the ordinary existing
executor still refused even a single `EventSubscription` insertion. The
new File CLI regression failed before the change with `shared S1 admission
refused ... the conservative gate refuses descriptors, the restructuring
check names no change in them`. It now passes on both exact profiles:

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::existing_registry_leaf_membership_inserts_and_removes_exact_registry_records
```

The test creates its own compact configuration, adds a source-bound
subscription, records the complete stored projection, applies, exports,
re-imports the original source and removes the subscription. It compares
the complete registry, original/final schema and application rows, empty
ConfigSave, exact reversible XML apart from regenerated ConfigDumpInfo,
and a byte-identical no-stage repeat. No platform process is used.

Membership admission accepts only checked harmless descriptor deltas
whose exact root identity, object operations and physical row changes
agree with the existing complete graph projection. It can consume only
the specifically proved deletion marker. Root non-membership properties,
Role security, WebSocket runtime, unrelated reasons, EDS work and unproved
extension state do not enter this route. It is used by the shared
File/PostgreSQL planner. The SQL Server adapter binds the exact staged and
replaced parts, complete snapshot guard and removed row census before the
legacy owned-form/template analyzers; the removed rows use existing
transactional deletion and recovery, and the projected registry uses the
ordinary service epoch. This does not declare an additional exact SQL
profile capability in advance of measurement.

```text
cargo test --locked -p ibcmd-config-apply --lib existing_registry_membership_binds_sql_rows_and_shared_postgres_publication
cargo test --locked -p ibcmd-config-apply --lib retained_sql_
cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings
cargo test --locked -p ibcmd-config-apply
```

The SQL/portable test covers insertion and removal of StyleItem on each
profile (four synthetic stage snapshots), exact projection in the
PostgreSQL portable output, locked-context refusal, missing deletion
marker, physical staged digest drift, preserved schema and no structural
plan. The retained SQL tests and complete config-apply suite also passed.
These tests do not substitute for live SQL Server/PostgreSQL publication.

An additional synthetic regression showed that a conservative harmless
removal verdict and successful registry projection were insufficient when
an unchanged Style body still referenced the removed StyleItem. The new
test `removing_a_style_item_cannot_leave_a_retained_style_body_reference`
failed on the preceding commit, then passed on both profiles after binding
the complete versioned Style body inventories to the old and effective
typed StyleItem sets. No unknown Style asset or dangling reference is
published. All five retained/membership SQL and portable tests and strict
all-target clippy for both affected crates passed. The associated mixed
Style-body-changing transition remains independent acceptance work.

The expanded native File oracle validates four isolated membership stages
on frozen ~4 MB native controls. The 8.3.27 source cases each change only
24 descriptor paths plus Configuration; the 8.5.1 cases change 27 plus
Configuration. They exclude the two unresolved conservative-check
families and WebSocket runtime. The separate paired SQL oracle now plans
eight such cases (two directions, two profiles, two backends) with the
actual native stage cloned before either application and an own-source
reverse transition. Verified dry runs and all five SQL comparison unit
tests passed. No native or SQL writing reference was executed by dry run.
The File estimated peak is 2,332,925,331 bytes above a 15 GiB reserve;
the paired SQL peak is 2,885,681,152 bytes above a 20 GiB reserve. At the
check F had 16,158,760,960 bytes free; both native plans were ineligible.
The full same-stage evidence, exact SQL profile admission, Role/security
membership and the remaining families are still acceptance work.
