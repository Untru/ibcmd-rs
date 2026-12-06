# First extension installation preflight — #840

Exact base `5fa0cfe38aaa6d838293a64e65a418526e0eea24` includes the
held #898/#902/#903 metadata custody. This increment recovers the useful
parts of draft #841 (`b43a94b5b89320aadd103cfcbf23de0963ebd06b`), not its
entire historical command, alternate graph or platform-dependent probe.
It does not implement first registration or activation.

## Evidence distinguishing authoring and persistence

- Historical `fd49c5e52`, `native-extension-create-descriptors-20261203.md`:
  six independently retained File/PG/MSSQL images, both exact 27.2214 and
  85.1529, 18/18 complete native default root/role descriptor witnesses.
  All 18 initial active manifests contain distinct unclassified opaque
  identity descriptors. The SQL native creation also changes ordinary
  database-copy/service information and platform-managed licensing state.
  The observed base-shared registry identity and first-generation epochs
  still lack an independently evidenced origin/custody contract. These
  observations must not be translated into reusing, fabricating or changing
  any opaque, licensing, instance or security state.
- Historical #841 `standalone-root-identity.md`,
  `first-namespace-allocation.md`, `own-update-input-20261204.md`,
  `live-empty-registry-refusals-20261204.md`: strict own package/source and
  exact transient runtime applicability were measured on all three claimed
  builds, and the authored 57-file intended 1.2.0.8 update reproduced its
  complete source. Persistent first installation was **refused** without
  changing an empty extension registry/CAS/stage. Transient compatibility,
  empty observations and compiled descriptors are not active creation proof.
- Read-only review of the retained Git first-install/unsigned-lifecycle
  history and the F autonomy evidence filename census found the explicitly
  prepared, not executed `extension-lifecycle-oracle-plan-20261203.md` and
  existing registered-extension stage/update evidence; no result established
  a legitimate persistent unsigned initial active graph. No new native or
  live database operation was used in this review.

The first-install diagnostic uses the same bound complete source/graph
admission as the existing stage route but separates the requested XML
dialect from a readable standalone container's storage compatibility.
It consumes exact private copies of sealed source and optional lookup-only
main source trees, revalidates the originals and uses the existing own
strict CFE compiler/exporter. It verifies the outer Configuration UUID
instead of treating the module-group UUID or a manifest key as evidence.
The ordinary standalone and existing-active source exporters now share this
outer UUID check. Neither the standalone diagnostic nor its wider read-only
compatibility grants another persistence route.

Optional target observations use the existing held complete ordinary
File/PG/MSSQL registry and active CAS readers, settled generation checks and
selected logical graph validation. An explicitly proposed physical registry
UUID remains distinct from the authored configuration UUID; all observed
registry names and identities are checked for collisions. There is no SQL
writer, registry allocator, security/profile edit or native process in this
diagnostic. The requested profile is not an independently verified running
build; an externally supplied main reference-source tree is not automatically
bound to the target's active main configuration. These distinctions are
reported explicitly. `publication_supported` is always false and the native
`config extension create` command remains refused.

For an already registered code-only extension's measured first physical
namespace, retain the established existing transition but strengthen its
allocation prerequisite: complete compressed and brace framing, actual
single-part sized Params row, exact physical names, all main/system/neighbor
DBNames entries rather than only counters. Reject underreported counters,
retained-identity reuse and empty/nil requests. The existing registered
namespace path is unchanged. This is not initial registration.

## RED evidence

- `cargo test --locked -p ibcmd-restructure --lib extension::tests::fresh_namespace`
  at the unchanged header-only behavior exposed three failures: 81 allocated
  despite a retained mapping numbered 110, a retained UUID reused under a
  different kind, and an empty request treated as a new namespace. Positive
  counter/reservation control passed (1/4 before the fix).
- `cargo test --locked -p ibcmd-dump --lib cfe_root_descriptor_must_match_manifest_configuration_identity`
  with the old shape-only root admission: 0/1, `unwrap_err()` on `Ok(())` for
  an unrelated manifest UUID. Exact retained outer UUID is accepted; the
  inner module-group UUID and wrong UUID are refused after the fix.

## Current exact code checks

Implementation commit `8e3e23e05f91c581ba7e031249b876fe910e6aa8`, tree
`bf475f3dff76d21fd318c5ef5354d7fe66cc5baa` (subsequent evidence-only
commits do not change the tested implementation).

| Command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-restructure --lib` | 75 passed (4 fresh-namespace controls) |
| `cargo test --locked -p ibcmd-dump --lib mssql_dump::extension::tests::` | 12 passed incl exact outer UUID, trailing root text refusal, unchanged native 27/85 extension export fixtures |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features dropin::` | 133 passed, no ignored |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features mssql_extension_restructure::tests::first_extension_namespace` | 4 passed |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features extension::build::tests::` | 7 passed |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features dropin_cli:: -- --test-threads=1` | 24 passed incl actual own PATH-empty diagnostic, malformed target refusal and native command refusal |
| Physical-adapter policy guard and `-SelfTest`; OpenSpec strict | PASS, unchanged baseline |
| `cargo clippy --locked -p ibcmd-dump -p ibcmd-restructure --all-targets -- -D warnings` | PASS |
| `cargo fmt --all -- --check`; `cargo xtask affected --base 5fa0cfe38aaa6d838293a64e65a418526e0eea24` | PASS; full affected closure requires integrated `xtask ci` and is not replaced by this scoped proof |

Current actual File diagnostics on fresh own 8.3.27.2214 and 8.5.1.1529
compact disposable images: ordinary authored source-only compilation,
graph-only CFE, strict CFE plus source, complete empty-held ordinary registry
and explicit candidate ID observation. Actual 1CD bytes before/after are
equal and no recovery backup is created. Mismatching edited Version refuses
before target effects. Both dialects also pass strict contextual source and
CFE comparison on a small authored extension with an adopted Language and
own CommonModule against its explicit bound main reference-tree copy;
the same modern package verified on the declared 85.1150 source dialect.
That is not runtime proof. The previous populated File 85 #903 stage
control also reran; its immutable original SHA-256 remains
`be6b7623e6e806546347f9b1bd401de3ce5c92ccadda9ba7538e0326e4bb9234`.

Actual PostgreSQL held read-only wire adapter: two profiles × 6 synthetic
cases (empty, populated, prepared refusal, incomplete selected CAS refusal,
changed catalog identity refusal and uncertain completion refusal), exactly
one read-only transaction and no DML. Actual MSSQL held-reader callback:
two profiles × 4 synthetic ordinary cases (empty, populated, prepared,
incomplete selected CAS); fixture forbids all write methods. Pure candidate
registry tests refuse the existing physical UUID, reused configuration UUID,
case-equivalent name and nil/non-distinct candidate identity. These synthetic
controls do not establish real SQL initial publication or exact runtime identity.

## Immediate temporary-resource cleanup

Before worktree creation the exact owned paths were absent. Free C/E/F
bytes were 26,544,136,192 / 270,569,869,312 / 251,123,761,152; reserves
were 8 GiB C and 100 GiB F. Tests used `TestScratch` and one isolated
target at `F:/ibcmd-840-autonomous-first-install-target`, three build jobs,
debug info and incremental cache disabled. The test temporary root was
verified empty after every successful and failed cycle. The one 1,332-byte
public pinned rights-order XML needed to compile the unchanged dump tests
was verified against exact fixture pin `e059932b527bc6e7e3f33916a30c225039076588`
and removed immediately after its last compilation. No actual SQL database
was created. All File fixtures were private disposable cases; immutable
frozen original hash verified unchanged. No generated CFE, source trees or
full database copy retained.

Final exact owned target: 3,792 files, 3,054,545,491 bytes (2.8 GiB);
no active owned process or reparse-point paths. `cargo clean` removed it and
actual absence was verified, as for the empty test and policy temporary
roots. Free C/E/F bytes before this target cleanup:
24,875,110,400 / 270,697,308,160 / 250,147,909,632; afterwards
24,874,348,544 / 270,697,308,160 / 252,908,539,904. The isolated clean
worktree (106,286,220 bytes before evidence addition) is retired after this
evidence commit. Git retains the branch and compact evidence only. Volumes
are shared with other concurrent agents; free space is actual point-in-time
measurements and not an estimate of their resources.

## Remaining acceptance

An initial-register/activate writer requires independently established
legitimate ordinary registry identity, epoch and service ownership, exact
native-free active package persistence semantics and complete transaction
pre/postimage/rollback on both required profiles and all backends, while
preserving the platform-owned security, licensing, instance and unrelated
data. The Coverage 1.2.0.7 → 1.2.0.8 structural addition with preserved
application references and values still requires a legitimate initial
installation. Do not claim closure from these prerequisite checks.
