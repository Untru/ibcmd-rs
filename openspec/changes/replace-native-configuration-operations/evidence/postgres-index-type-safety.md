# PostgreSQL index-owned type safety

This is a bounded safety correction for #817. It does not enable populated
application-table migration or complete the native-free acceptance.

The installed 1C PostgreSQL writer can create a composite and automatic array
type for an explicit `CREATE UNIQUE INDEX`. A rollback-only writer matrix
observed types on a composite-key unique index, and none on a single-key
unique index, plain indexes, primary keys or UNIQUE constraints. No key-count
heuristic is introduced; reservations conservatively cover all potential
explicit-unique-index type names. These persistent definitions were absent
from the empty-table recreation witness and recovery postimage.

The neutral `postgres_apply::index_types` reader retains every index,
including indexes without types. LEFT JOINs and explicit OID/typrelid/array
linkage checks reject incomplete definitions. The raw type catalog, actual
names/namespaces, owner/ACL, comments and labels remain bound. Function
references are read as OIDs instead of regproc display names. A recreation
witness substitutes only verified own OIDs and canonical generated names;
all remaining properties must match the typed writer. Unrepresented source
annotations or displaced array names refuse before the original is dropped.

Final and NG potential explicit-unique-index row/array names are reserved under the
existing persistent catalog locks before CREATE. Recovery checks the full
raw index/type postimage; later annotations or name displacement refuse
without overwriting the current state. Structural artifacts missing the
new index facts fail closed rather than receiving an empty proof.

The same investigation reproduced first-recovery loss of table, column and
index comments, and REPLICA IDENTITY FULL. `shape::raw_catalog` now owns the
existing complete catalog query for both typed shape witnesses and exact
physical state guards. Definition retains this raw catalog proof with the
raw index identities. Every DROP target and every known-empty original to
recreate needs a complete proof before even a disposable recovery probe is
created. Known empty recreation may replace only proven own OIDs; all
persistent catalog properties, original names and namespaces compare exactly.

Missing legacy proof fields are explicit `None` and omitted on serialization,
preserving the old producer's context hash. Compatibility is available only
for explicitly untouched tables/core definitions on recovery without DDL;
it does not erase a present proof or authorize a DROP. This preserves body-only
recovery and its current untouched type objects. No public flag can bypass
the destructive proof requirement.

The permanent live cases use disposable, genuine clean-room native-derived
stages for 8.3.27.2214 and 8.5.1.1150. Candidate processes have an empty PATH
and invoke no platform process. All twelve negative cases first failed on
the unchanged executor for the intended reason: publication discarded an
index row/array annotation or displaced name, or recovery discarded such a
postimage change. The corrected cases check both the expected refusal class
and unchanged configuration fingerprints and complete public type facts.
Six first-created-type and eight first-created general-catalog loss cases
also failed for the intended reason before their fixes and pass as unchanged
refusals on the final source: 26 negative live cases across both profiles.

Additional live checks cover all four final/NG row/array reservations and
ordinary empty-table application/rehearsal/repeat/exact recovery on both
profiles. Ordinary unit checks cover missing/broken links, own-OID-only
normalization, retained annotation/ACL facts and legacy missing proofs.
Security labels are captured and compared; no provider-backed live label
claim is made by these fixtures.

The final frozen-source matrix contains 38 successful selected live runs:
the 26 negative cases, ordinary empty/recovery and reservation checks on both
profiles, ordinary first/repeat/rehearse/failure/recovery on both profiles,
four legacy-proof checks and two authentic older-producer body recoveries.
The latter load the old binary's original manifest and verify its original
binding without rewriting or recomputing it; later untouched type annotations
remain present after recovery. Ordinary crate tests pass 236 cases, with ten
explicit environment-dependent tests ignored by default, and all-target
clippy with warnings denied, formatting, policy and strict OpenSpec pass.

The earlier 19-step `cargo xtask check` is a checkpoint before the final
first-recovery extension, not a final-source full-CI claim. The final source
is covered by the focused tests and live matrix above; the parent integration
still performs the combined required checks and a fresh independent review.

Validation commands:

```text
cargo test --locked -p ibcmd-config-apply --lib
cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings
cargo test --locked -p ibcmd-config-apply --test postgres_index_type_live -- --ignored --exact <selected-test>
cargo test --locked -p ibcmd-config-apply --test postgres_structural_live -- --ignored --exact empty_structural_stage_publishes_and_recovers_exactly
```

Live tests require an explicitly selected owned disposable database through
the existing `IBCMD_RS_PG_TEST_*` environment contract. They must never be
pointed at a retained reference database. The immutable local manifest binds
the exact source, test binaries, RED/GREEN receipts and clone cleanup proofs;
the parent integration retains the required CI and independent review gates.
