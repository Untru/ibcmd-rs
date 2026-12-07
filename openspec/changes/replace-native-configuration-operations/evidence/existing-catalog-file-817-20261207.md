# Existing ordinary Catalog addition — File #817 (2026-12-07)

Exact starting master `16b1fdeebbb026742bbf2de1cb6ca5bfefa877f7`.
Recover the measured history selectively: typed values `f60d44892`, typed S1
admission `0d8226654`, File record generation `9ea2fda70`/`9a5bddc7c`, bound
publication `b34ecfdc4`/`ff046366f`, complete SI epoch `d0e4a630d`/`d853917d4`
and the narrow exact 1529 allocation `24ad63dc9`/`e49331ecc`. Preserve the
current S1-G composite discriminator and existing SQL rendering semantics.
The physical slot check also retains the safety lesson of `be8ccecbb`.

The earlier native comparison in `file-structural-consumer.md` established
the 27 populated File rebuild value protocol; the exact 1529 allocation
comparison is documented in the historical
`portable-existing-1529-name-allocation-20261203.md` (`9389235ca`). It is not
replaced by an own-generated expected result. No current native tool was run.

## Failing-first and own File receipts

`cargo test --locked -p ibcmd-config-apply --test catalog_existing_file`
was RED on unchanged master: the own initial publication succeeded, two
synthetic application rows existed, and the ordinary next stage refused
`metadata descriptor changes require a typed service transition`. The exact
prior whole-file and backup bytes remained intact.

The corrected suite is GREEN 4/4. The ordinary Catalog starts with an own
bounded variable string; two populated records retain their identities,
all original scalar values, and native indexes. Add a second unindexed
bounded variable string, using the typed default and measured regenerated
row version. The test records the exact ledger policy:

| Target | Old DBNames max | New attribute number | Preserved application records |
|---|---:|---:|---:|
| 8.3.27.2214 (append policy) | 56 | 57 | 2 |
| 8.5.1.1529 (exact reusable ledger policy) | 56 | 55 | 2 |

The previously allocated attribute number is unchanged. The new attribute
has an empty string; the two fresh row-version halves agree with the
first native object content generation and physical live-record ordinal.
Actual indexes are verified. The stage is consumed. The whole-file backup
equals the preimage. Repeated empty-stage apply leaves both published file
and backup byte-identical.

The independent plan test checks all 16 cache payloads plus the SI version
map, non-cache Params preservation, and exact planned postimage fingerprint.
A real application record is changed after plan capture while the complete
configuration snapshot remains identical; the stale physical plan refuses,
preserving source and its prior backup. A fresh held plan then publishes its
complete expected configuration fingerprint. Removal, unexpected actual
field layout, and an occupied exact 1529 physical allocation are separately
refused without changing either the file or backup.

## Affected regression and gates

- `cargo test --locked -p ibcmd-config-apply --test catalog_existing_file -- --nocapture`: 4/4 (both target profiles, actual compact File databases).
- `cargo test --locked -p ibcmd-filedb -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-config-apply --lib`: 560 passed, zero failed, three existing ignored oracle-dependent tests. In particular the fresh File record-object test proves generation zero for empty allocation and one for first populated write. The earlier suite run lacked 12 pinned public XML inputs and failed on `NotFound`; copying just those exact blobs from the already verified submodule pin resolved all six fixture-only failures.
- `cargo clippy --locked -p ibcmd-filedb -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings`: passed; the final File dispatch/physical-binding delta repeated the targeted 4/4 and config-apply all-target Clippy successfully.
- `cargo test --locked -p ibcmd-rs --lib dropin::first_profile::tests::file_structural_name_policy_preserves_exact_build_selection --no-default-features`: 1/1 on the original cohort. The independent review tightened the exact-build selector; see the corrected contract below.
- Strict OpenSpec valid, physical-adapter guard/self-tests passed. Four new guarded production paths are registered with empty occurrence lists; every prior allowance remains unchanged. No new dependency or vendor change.

This is an ordinary, unsigned, additive bounded File case. Unmeasured
Role-coupled, separation, extension, registration, populated companion-table,
removal, other field type/shape, mixed body/state changes and unclassified
allocation are not admitted. The SQL executors refuse any unconsumed File
structural plan; the measured PostgreSQL populated-table executor/recovery
chain remains a separate #817 integration. There is no claim of full native
stdout or populated current SQL parity. No real SQL database, runtime access,
tenant data, security policy, licensing state, native executable or opaque
state was created or changed for this increment.

## Independent review corrections (2026-12-07)

Base `fec98f0d8e2844a72f6346fbf75cec405f57c219`; first correction
`a73c89ade472f16b2902310514085a89e8cec90e`; final correction
`dec2ef65af687a60e083682e9a99ccfaa75175b2`. On the uncorrected base,
`cargo test --locked -p ibcmd-config-apply --test catalog_existing_file`
gave 4/4 previously green and four RED controls: wrong coarse target,
unclassified actual application relation, duplicate global number, and
entry above the allocation header. Each RED fixture was a disposable
clean-room structural-consistency case with an unexpectedly successful
publication. An additional independently failing control (two ordinary
Catalogs, unbound application column in an untouched sibling relation)
remained RED before the exact column census was added.

The correction binds an explicit **8.3.27.2214** or **8.5.1.1529** target
to the held structural context. An absent, coarse, mismatched or other
unmeasured exact build does not admit this structural transition. The
first, module-only and no-stage routes keep their original profile
behavior. The numbering policy is not inferred from compatibility or
source format. 8.5.1.1150 is not admitted by this measured structural
route merely because it previously used append numbering.

The held main DBNames book must have valid UUID/role identities, unique
global numbers and case-normalized owner/role pairs, nonzero entries at
or below the representable header. Each declared table/sub-table identity
and allocated attribute role must be bound to the ledger. An allocated
attribute or line-number role cannot serve as a relation identity. A
numbered tabular-section line field must bind the same section owner;
standard unnumbered register line fields remain unallocated. Historical
append-only entries need not have a current physical field, but they
remain occupied. Exact 1529 retains its narrower measured free-slot
admission and refuses cleanup cases not yet modeled. This check does not
change the permissive read parser or unrelated allocation-route behavior.

The physical relation set must equal the union of the measured original
File core catalog and the held typed DBSchema. Application column names
and order must match the same `physical_tables` projection as the shared
planner and File materializer, including untouched application relations.
Unknown table/column layouts fail closed. The existing target's exact
definition, index/layout verification and global proposed-attribute check
remain in place. No core content, unrelated application rows, or security
state is used to invent allocations.

Independent self-review of `a73c89ade` proved two further failing controls:
a physically consistent synthetic table declaration used either the allocated
attribute or line-number role as its relation identity. Both negative tests
unexpectedly succeeded in publication before the role check. Both now refuse
with the source and previous backup byte-identical.

Final `catalog_existing_file`: **13/13**, including all seven observed RED
regressions, duplicate owner and wrong declared ledger-role controls,
explicit build/profile mismatch, both exact populated positive cases and
coarse repeat/no-op. The original physical file and previous backup are
byte-identical on every refusal. Both positives retain two rows and all
ordinary original scalar values/indexes; 2214 max 56→57, 1529 max 56 with
new allocation 55. The physical adapter policy is green with the existing
unchanged baseline, including the final role correction. The preceding
correction `a73c89ade` also passed the complete `ibcmd-restructure` and
`ibcmd-restructure-engine` lib suites, the config-apply `portable::` and
`file_apply::` regressions, and all-target Clippy for those three crates.
No new dependencies, native executable or live SQL.

## Integrated review follow-up (#917)

On the previous exact tip `b5581c082498521440dd31d71c9d0cd6e672e4c4`,
the existing `file_snapshot::existing_module_refuses_registration_and_incomplete_or_unclassified_stage`
refused publication but failed the expected `metadata descriptor` diagnostic.
Preserve that prior diagnostic while retaining the exact supported build
requirement for structural publication; the existing test is unchanged.

Three new RED controls independently added a real ordinary Catalog attribute
with physically staged, unchanged sibling scalar CommonTemplates: an
identical malformed body, an identical unknown body suffix with complete
versions membership, and an identical body with nil version identity.
Each previously published unexpectedly. Reuse the ordinary provider's
declared-root template scan, retained descriptor and complete prior/new
body codec validation, owner/body version admission and copy-owner binding
for the structural route. The existing complete unrelated-row byte and
storage-attribute equality check still forbids changing a template body in
this structural transition, even if otherwise a valid scalar format.

Final actual File compact fixtures on both explicit profiles: all 18/18
`catalog_existing_file` controls, including the original 13, three RED→GREEN
template refusals, valid unchanged text/binary/empty-template siblings, and
a valid changed template refused. Every refusal compares the original whole
file and prior backup. Valid sibling application confirms the unchanged
template bytes, consumed stage and exact preimage backup. All 18/18
`file_snapshot` controls passed, including the previously failing legacy
diagnostic and the retained module-only/first-generation routes. No native
platform executable, external SQL database, security state or user data
was used; only the compact own-created File cases and pinned public XML.
