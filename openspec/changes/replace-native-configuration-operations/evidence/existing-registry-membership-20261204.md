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

## Frozen native cohort replay and PaletteColor follow-up

The sealed `d19d74e406a40038ae36707edf5a95cdccb763a6` test binary (SHA-256
`ac46e057231b1744d67fd229f18b3fb740ee4094d526f54a704589332f2a9b2d`)
was exercised on the four generated native before images. The original
authored source and the canonical native export are not the same file map.
The amended driver verifies the independent saved export hashes and
isolates only the membership delta. It preserves and separately records
unrelated differences already present in the own baseline (three Form.xml
paths on each profile); full native source equality is not claimed.

The first real own publication receipt SHA-256
`bcaf203d1f5b4133fc44e9c53f538248711cac612c789a25c43e8ce7cd701bfe`
records all twelve commands succeeding on each of the two 8.3.27 cases
(24 descriptors added or removed, then the reverse). Exact edited XML,
application data, physical schema, empty stage and repeat checks passed in
both directions. The reverse **compressed** registry bytes differed, so
the raw strict classification remains failed pending complete inflated
payload comparison; the driver now records both comparisons independently.
The two 8.5.1 cases refused at source import before publication: a missing
PaletteColor root family and a mismatching Configuration readback.

The versioned root model already proves PaletteColor is a V76 root slot.
The legacy source-overlaid family lookup omitted it. The permanent File
test was red with `Configuration.xml names a child kind PaletteColor no
family holds` and, after the folder mapping correction, `the root row has
no family for the tree's PaletteColor objects`. Both source and dump now
use the shared shape-aware slot vocabulary. A further red assertion proved
that the first PaletteColor was staged with a stale version feature.
Native saved 8.5 controls have exact `216/{80501,0}` without palette and
`217/{80501,1,{palette-feature}}` with it. The source overlay and the
source-bound membership planner now reconcile this feature without changing
unrelated feature identities or compatibility. The File regression passes
the complete first/last PaletteColor cycle, including the effective version
feature, on 8.5.1.1529; the two EventSubscription cases continue to pass.
Live SQL and isolated native same-stage comparisons are still required.

The sealed iter build from `b6ff4184ce2275e476d4d4a1c5f3ee79e61ce935`
(SHA-256 `e1257805a010b3a13ce1edbce5a28dd381d99d6c1c1c979060dfb1b6cfb41efd`)
ran all four compact own File cases, receipt SHA-256
`d092c014c67499a347a85c6adf9ca9c0a50cf4776a9825f8d088a9e0382404e8`.
Each completed 12 commands: source forward and reverse imports/applies,
all corresponding exports, both repeat applies and physical snapshots.
All **4/4** passed exact own XML, schema, application-data and full inflated
registry restoration; the original native registry's compressed stream
was encoded differently on reversal in **4/4**, but the complete decoded
bytes and hashes matched. The raw strict result therefore remains 0/4;
this is not four failed publication transitions or four full native source
parity passes. The three pre-existing Form.xml differences on each profile
were explicitly preserved, with every other retained source file unchanged.
Their common missing node is `<AutoCommandBar name="" id="-1"/>` before
`<Attributes/>`. The body from the saved common form has exactly the same
inflated hash as the sparse writer witness on each platform. The native
export/corpus distinction is recorded in the [sparse form evidence](sparse-empty-managed-form-20261203.md).
No baseline was weakened; a generated native corpus variant and decoder
correction still need their independent verification.
