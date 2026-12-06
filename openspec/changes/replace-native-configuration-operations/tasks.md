# Tasks — #817

- [x] 1-check. Implement the read-only main `config check` route on all three
  backends, with native empty/prepared/applied and corrupt-descriptor controls,
  immutable metadata integrity validation and exact nonmutation proofs.
  Distinguish it from BSL compilation and from repair of interrupted operations.
  [Complete own-only matrix](evidence/native-config-check-controls-20261203.md):
  152/152 normal/force checks on the same sealed candidate, 104 successful
  healthy results and 48 expected integrity refusals, all unchanged and
  no export, on both profiles and all three backends. Historical native
  File controls and exact synthetic SQL negative setup are bound separately.
- [ ] 1-repair. Implement native-free main `config repair` and safe continuation
  of an interrupted publication, with exact native stage/marker semantics,
  physical generation recovery on File/PostgreSQL/MSSQL and both builds.
  Real native interrupted images and mode controls prove the recovery paths;
  the settled no-op alone is not completion.
  Oracle controls: [native recovery matrix](evidence/native-config-repair-20261203.md).

- [x] 1. Audit all declared command/backend routes and process call sites;
  link existing open work without taking over another assignee.
- [x] 2. Implement atomic multi-table File publication with failing-first,
  invalid-later-target, late-refusal, growth and single-table compatibility tests.
  Evidence: [verification](evidence/file-publication-verification.md), source
  `3211a468`, 56 FileDB tests, full CI 37/37 and independent APPROVE.
- [ ] 3. Define and extract the backend-independent apply snapshot and plan
  from the measured MSSQL semantics without weakening admission or recovery.
- [ ] 4. Implement own File apply, including service state and restructuring;
  cover first load, subsequent changes and repeat.
- [ ] 5. Implement own PostgreSQL apply and remaining configuration routes,
  including transaction, DDL, migration and service state.
- [ ] 6. Complete the MSSQL classes still requiring native apply/repair and
  replace platform-tool dependencies of extension/managed routes.
- [ ] 6b. Generate first Catalog/Document attributes and tabular sections;
  preserve root/member registry preorder, exact DBNames/schema/SI evidence,
  and profile-specific positive/negative tests without backend changes.
- [ ] 7. Inventory and implement remaining native command families and options;
  a recorded unsupported command remains open acceptance work.
  [Current command contracts and exact remaining evidence](evidence/task7-command-contracts-20261205.md).
- [ ] 7-extension-bundle-export. Implement protected own directory export of
  all active local extensions, complete/atomic publication on File, PostgreSQL
  and MSSQL, both exact profiles; empty, corrupt, collisions and nonmutation
  tests. Exact native bundle format remains separate. [Design](design-extension-bundle.md).
  [Own live matrix](evidence/task7-bundle-and-separators-20261205.md):
  File/PG complete populated controls on both profiles; MSSQL empty on
  both, populated setup blocked by host policy and not proven.
- [ ] 7-extension-bundle-import. Implement complete preflight and atomic
  batch import on all three backends and both profiles, repeat and recovery;
  not independent named commits. [Design](design-extension-bundle.md).
  The complete pure plan binds all existing peers, captured generations and
  one checked stage postimage (7/7 tests); [preflight design](design-extension-bundle-preflight.md).
  The connected File/PG/MSSQL physical stage and isolated Source compiler
  are implemented. [Connected stage evidence](evidence/task7-connected-extension-stage-20261205.md).
  Populated SQL verification, wider states and exact full native acceptance
  remain open.
- [ ] 7-extension-load-stage. Admit named compatible CFE and atomically
  stage the complete checked nonstructural candidate on File/PostgreSQL/MSSQL
  on both exact profiles, without platform processes. Prove no-op and
  refusal/nonmutation before closing. [Design](design-extension-load-stage.md).
  Connected route and checked graph reuse are implemented; see the same
  [matrix](evidence/task7-connected-extension-stage-20261205.md).
- [ ] 7-extension-save. Save the complete admitted settled local extension
  graph as a standalone verified CFE on File/PostgreSQL/MSSQL and both
  profiles. Preserve the original packed manifest and all logical payloads;
  compare complete graph, refusal and nonmutation; wider prepared and
  exact native container semantics remain separate. [Design](design-extension-save.md).
  [Sealed File/PG CFE graph replay and fixture MSSQL](evidence/task7-fixture-cfe-continuation-20261205.md):
  fourteen positive File/PG saves on both profiles, complete packed graph;
  populated MSSQL and wider state scope remain open.
- [ ] 7-data-separation-list. Implement the documented declarative separator
  name inventory on all three backends and both profiles, with protected
  read-only admission, exact metadata identity and refusal tests. Native
  stdout serialization and wider state acceptance remain separate.
  [Design](design-data-separation-list.md).
  [Own live matrix](evidence/task7-bundle-and-separators-20261205.md):
  four populated File controls, empty PG/MSSQL on both profiles; populated
  SQL and exact native output still unproven.
- [x] 7-extension-export-pg. Implement named full active-image
  PostgreSQL extension export using the shared CAS/source codecs, one
  protected registry/content/base generation and atomic output. Prove both
  observed profiles, complete active-graph source, corruption/refusal and
  unchanged database/cleanup. Prepared and batch routes remain separate
  acceptance. [Design](design-postgres-extension-export.md).
  [Own-only live proof](evidence/own-postgres-named-extension-export-harness-20261205.md):
  both exact profiles, six complete source trees and eight expected refusals,
  all read snapshots unchanged; native XML byte parity and writes outside
  this active-image scope remain separate.
- [ ] 7-export-query-pg. Implement main `config export info/status/objects`
  on PostgreSQL with one protected read-only generation and the existing
  native output/selection contract. Prove route and snapshot ownership in
  offline tests and compare native query bytes and unchanged physical state
  on both PostgreSQL platform profiles before marking this item done.
  [Final query replay](evidence/postgres-query-eds-ownership-20261203.md):
  107/108 matching controls, including all explicitly selected runtimes.
  The sole mismatch is one dialect byte in the truly empty, unbound 85
  runtime: explicitly selecting 1529 already matches native; the empty
  physical image cannot determine the missing runtime, so the documented
  default is retained. Synthetic Configuration/Language selections are not
  yet proven and prevent full closure.
  [Confirmed transaction and query receipts](evidence/postgres-query-snapshot-receipts-20261206.md)
  now enforce exact read-only snapshot receipt and row counts before publication;
  the focused component and CLI regressions pass. The remaining native
  selection/runtime acceptance above is unchanged.
- [ ] 7-extension-query. Implement local extension `list` and `info --name`
  with a shared, strict active-registry reader and exact native stdout on
  File, PostgreSQL and MSSQL. Prove empty, prepared, populated, ordering,
  controls, missing name and unsupported registry states; all inputs remain
  unchanged. Extension mutation and remote/authenticated scopes stay open.
  The measured local matrix passed. PG now confirms exact BEGIN/COMMIT
  tags and transaction status before publishing stdout; the mixed active
  zero/nonzero-digest wire replay and failure controls pass. Actual native
  SQL prepared/mixed states and the Linux oracle remain unproven.
  Evidence: [native registry queries](evidence/native-extension-registry-queries-20261203.md).
- [ ] 7-extension-create. Derive the measured default extension creation
  graph for both profiles and all three purposes. Prove native acceptance
  of the own unsigned manifest, registry metadata and generation semantics
  before wiring atomic File/PostgreSQL/MSSQL publication; preserve existing
  licensing and unrelated data ownership guards. See
  [design](design-extension-create.md). The pure descriptor graph now
  matches all eighteen measured native roots and roles after the explicit
  identity/name/footer normalization; [evidence](evidence/native-extension-create-descriptors-20261203.md).
  [Owned lifecycle oracle plan](evidence/extension-lifecycle-oracle-plan-20261203.md)
  binds the 36 exact backend/profile/purpose probe cases; actual native
  acceptance and production lifecycle publication remain open.
  The reusable authored unsigned graph now has complete six-profile/purpose
  descriptor/source tests. [Fixture/ordinary identity audit](evidence/task7-fixture-cfe-continuation-20261205.md)
  distinguishes verified artifact creation from persistent registration.
- [ ] 7-extension-update. Implement measured local active-registry flag and
  named security-profile mutations, exact native physical epoch transitions,
  atomic File/PG/MSSQL protection and precommit readback. Prove current and
  rejected states without altering the CAS graph or licensing data.
  See [design](design-extension-update.md) and
  [measured update evidence](evidence/native-extension-update-20261203.md).
  Sealed candidate File replay matched all 12 native changes across both
  profiles; SQL execution contracts are covered by offline backend tests.
  Both PostgreSQL profiles now pass seven own live transitions, two noops
  and six refusals each on the frozen preimages, with CAS/catalog preservation
  and cleanup. [Evidence](evidence/own-extension-update-pg-harness-20261205.md).
  MSSQL live replay and native same-stage repeat/profile-clear parity remain open.
- [ ] 8. Prove the complete candidate cycle without native executables on
  both platform profiles and all three backends, including application data,
  failures, repeat and recovery. Preserve immutable manifests.
- [ ] 9. Run the required verification and independent review for each
  increment; close #817 only when its complete acceptance holds.

## Execution breakdown for the complete apply cycle

The items below refine tasks 3–6 and 8; completing a storage primitive does
not complete its parent task. The full File/PostgreSQL/MSSQL cycle remains
the acceptance target. Apply `subagent-dev` to independent implementations
and `verify-change` / `review-change` to each integrated increment.
Use [the complete root inventory and parallel integration matrix](parallel-acceptance-matrix.md)
to avoid duplicate work and to bind evidence to the exact backend, profile,
operation, fixture pin and candidate; this does not replace the tasks below.

- [x] 3a. In `crates/ibcmd-config-apply/src/`, model an uninitialized active
  configuration explicitly, retaining complete row preconditions. Test an
  empty Config, missing versions in a nonempty Config, stale stage and
  interrupted schema state. Do not synthesize an active generation.
  Evidence: [snapshot verification](evidence/initial-state-snapshot-verification.md)
  and the unchanged-native-fixture cases in
  [portable first publication](evidence/portable-first-publication.md).
- [ ] 3b. Extract the configuration/service/schema snapshot and typed
  mutations from `mssql_config_apply` and `ibcmd-restructure-engine`.
  Existing MSSQL admission, row headers and recovery tests must still pass.
  Depends on 3a.
- [x] 3b1. Expose the existing pure S1 decision before SQL rendering,
  retaining all classification, cross-decoder and unexplained-change checks.
  Evidence: [typed decision](evidence/typed-structural-decision.md).
- [ ] 3b2. Bind genuine backend structural facts and connect the typed
  schema/names/cache/data transition to the common publication plan.
- [x] 3b2a. Retain the complete S1 engine plan in common publication,
  extract typed conservative row access, bind genuine structural facts and
  enforce refusal of unconsumed operations. Evidence:
  [shared structural plan](evidence/portable-structural-publication.md).
- [ ] 3b2b. Connect every structural table/data operation to backend execution
  and exact physical recovery; complete the native operation/default matrix.
  Research for two populated File RV tables on both platforms is retained in
  [native File matrix](evidence/file-rv-default-matrix.md); the bounded
  implementation and its independent review are tracked in 3b2b1 below.
- [x] 3b2b1. Admit the measured per-table File RV rebuild using the existing
  encoder. Prove two populated roots, physical live traversal, both-platform
  defaults, complete records/keys, backup/repeat and unchanged failure behavior
  through permanent generated tests and native-free candidate CLI comparisons.
  Implementation and four actual cycles are retained in
  [File multi-RV evidence](evidence/file-multi-rv-implementation.md);
  Independent implementation review approved all four fresh cycles, exact
  staged-copy exports, recovery/repeat and the old-guard RED. The integrated
  branch also passed all 17 migration tests and all-target compilation.
- [ ] 4a. Extend `crates/ibcmd-filedb/src/` with general table records and
  schema mutations needed by service and application tables, joining
  CONFIG-family changes in the same locked, verified private generation.
  Tests must cover mixed table writes, indexes, growth, table creation and
  rollback after a later failure, preserving unrelated data and backup.
- [x] 4a1. Reproduce and correct the measured complete text index key
  component (empty/braced values and secondary continuations) on both
  File profiles and both measured collations. Independent review read back
  all 8 complete generated Coverage snapshots and every physical index.
  Evidence: [text index](evidence/file-index-coverage-text.md). Other
  collations and arbitrary Unicode remain open under 4a.
- [ ] 4b. Connect the typed apply plan to File in `src/dropin/apply.rs` and
  `src/dropin/mod.rs`. Check source snapshots under the writer lock, publish
  all changes once and verify service/schema state. Depends on 3b and 4a.
- [x] 4b1. Consume the represented S1 rebuild in the held-descriptor File
  publisher, retaining complete operation/source checks and one atomic
  service/configuration/schema/data publication. Evidence:
  [File structural consumer](../../../docs/apply/evidence/file-structural-consumer.md),
  independently approved after 49 offline tests and saved native27 replay.
  This does not complete task 4b or the remaining structural classes/families.
  Both-profile defaults and per-table RV ordering are now measured and
  independently approved: [matrix](evidence/file-rv-default-matrix.md).
  Production integration and CLI acceptance remain separate open work.
- [ ] 3b2b2. Resolve measured direct reference attribute additions from the
  existing generated-type metadata graph, binding native NamesTables,
  root/descriptor and DBNames/schema identities. Reuse existing typed
  reference and XDTO lowering; prove zero default, populated preservation,
  repeat and exact recovery on all three backends. See
  [incremental reference design](design-incremental-reference-types.md).
  [Retained direct-reference family matrix](evidence/retained-direct-reference-families-20261205.md)
  proves the nine primary target kinds, including sparse multipart SQL
  stages and exact 1529 allocation, on all three backends and both builds.
  This covers populated plain Catalog owners; composite, new-target and
  broader structural owner/table-part transitions remain open.
- [ ] 3b2b3. Retained reference-owner own attribute changes: use the
  shared typed physical/schema and cache model, first qualifying a composed
  Document and registration-free ExchangePlan owner stage on all six
  backend/profile combinations with actual records, source and recovery.
  See [retained owner design](design-retained-reference-owners.md).
  [Six-case additive owner matrix](evidence/retained-reference-owner-fields-20261205.md)
  proves populated File engine controls, both File CLI lifecycles and four
  populated SQL lifecycles with exact source, repeat and recovery; broader
  owner changes and SQL refusal coverage remain open.
  - [x] Retained ordinary independent nonperiodic InformationRegister own
    Attribute membership: preserve dimensions, resources, surviving values
    and keys, and bind the complete registry/XDTO and allocation census.
    Qualify populated File/PG/MSSQL add/remove, repeat and recovery on both
    exact profiles. The 1529 initial-live-ledger route excludes historical
    retired Fld entries and does not widen unrelated direct-owner admission;
    subsequent register retirement/reuse and mixed families remain open.
    [Measured scalar/direct-reference membership matrix](evidence/retained-information-register-reference-20261206.md):
    populated File on both profiles and four actual MSSQL/PostgreSQL cases
    passed add, retirement, repeat, exact recovery, retained rows/keys and
    registry/XDTO checks; independent reviewer verified all receipt hashes.
    This closes the represented membership cohort, not historical reuse or
    other register roles. The final integrated matrix remains task 8a.
- [ ] 3b2b4. Complete own-field retirement for represented retained owners,
  preserve the removal-stage ledger and qualify delayed historical DBNames
  cleanup/reuse in explicit 1529, keeping append-only 27 unchanged. Prove
  populated deletion, later allocation, exact caches, repeat and recovery
  across all six backend/profile routes, with corrupt-census refusal.
  See [retirement design](design-retained-field-retirement.md).
- [x] 5a. In `crates/ibcmd-restructure/src/`, render PostgreSQL DDL from the
  existing typed physical table model, without translating T-SQL. Test
  every represented column/index type, quoting, defaults and unsupported
  cases. No platform process and no new external dependency.
  Evidence: [typed DDL verification](evidence/postgres-schema-rendering.md).
- [ ] 5b. Add a PostgreSQL snapshot and transaction executor in
  `crates/ibcmd-config-apply/src/` and connect `src/postgres_infobase.rs`
  / `src/dropin/apply.rs`. Read and write on one connection, lock/check
  preimages before mutations, run typed DDL/data/service changes and
  postconditions before commit. Depends on 3b and 5a.
- [x] 5b1. Protect the measured initial and empty-restructure PostgreSQL
  generations and recovery targets against type/index identity and
  persistent catalog drift, including automatic index-extension
  dependencies. Evidence: [catalog/index safety](evidence/postgres-index-type-safety.md)
  and [43-step CI and 32 fresh integrated cases](evidence/integrated-verification-37ce.md).
  Independent correction review approved. Populated structures and full
  backend/family acceptance keep 5b open.
- [x] 6a. Bootstrap real MSSQL first apply from an empty own-created base
  in `crates/ibcmd-config-apply/src/`, including schema, names, service
  caches and initial registrations. Reproduce the saved seven-row failing
  case first, then prove first apply and repeat without native tools.
  Depends on 3a; share semantics with 3b rather than inventing SQL-only rules.
  Evidence: [first publication](evidence/mssql-first-publication.md),
  [physical preimages](evidence/mssql-physical-first-preimages.md), and
  [integrated CI](evidence/integrated-ci-af4061.md). This closes the original
  first-load case for implemented families, not task 6b or the complete cycle.
- [ ] 6b. Replace the remaining measured-class admission gaps required by
  the complete cycle. Add coverage variants before fixes for mismatches
  originating in typical configurations. Preserve fail-closed validation
  for corrupt input; a supported valid input must be implemented.
  Implemented member subset: [initial Catalog/Document members](evidence/initial-object-members.md).
  Managed owned-form subset: [initial forms](evidence/initial-owned-managed-forms.md),
  with complete descriptor/bundle framing and root/member preorder.
  Information-register subset: [initial information registers](evidence/initial-information-registers-20261203.md),
  eighteen exact native planner and own File execution proofs.
  Report/DataProcessor, mixed service-order and 28 further own File proofs,
  all four composed SQL backend/profile first-apply and recovery tests:
  [composed first-publication checkpoint](evidence/initial-nonpersistent-composed-20261203.md).
  The four frozen full Coverage stages now pass the previous two hidden
  InformationRegister property comparison cases:
  [stored-field projection proof](evidence/information-register-coverage-projection-20261203.md).
  Empty ExternalDataSource subset: [initial external-data-source](evidence/initial-external-data-source-20261203.md),
  eight exact native planner proofs (no external connection); nonempty source,
  actual EDS backend execution, full source cycle and complete-family
  acceptance remain open.
  Nested external-source metadata is tracked separately in [child graph
  design](design-external-data-source-children.md); implement reversible
  native-compatible root, table, cube, dimension-table and inline member
  records, identity/reference validation and native-free backend acceptance.
  [Multiple native EDS owners](evidence/initial-multiple-nested-eds-owners-20261203.md):
  complete DBNames, NamesTables, XDTO and 12 owner streams on both profiles
  match in the permanent initial planner test and all four live File XML/CF
  cycles. [Existing File source and stage lifecycle](evidence/nested-eds-existing-change-red-20261203.md)
  passes eight exact retained-stage controls plus both previously refused
  original XML appended-field cycles. [Own SQL appended-field replay](evidence/retained-eds-field-sql-20261204.md)
  now passes PostgreSQL on both exact profiles and MSSQL 8.3.27.2214, with
  exact XML and changed EDB payload, preserved nonservice data/definitions,
  retained source identities and repeat. MSSQL 8.5.1.1529 still refuses at
  the undeclared exact-profile capability, with unchanged staged preimage.
  Other existing metadata mutations and independent exact-build MSSQL
  qualification remain open.
  - [ ] Reverse the measured trailing EDS Table Field append through the
    same typed cache and owner plan; reconcile exact Registry membership and
    XDTO/EDB payloads against the earlier independent projection, reject
    stale or retained references before publication, and prove full own-only
    inverse/repeat on each qualified backend. Do not broaden the independent
    MSSQL exact-profile qualification from a File proof.
    [Inverse evidence](evidence/retained-eds-field-inverse-20261204.md):
    both exact File profiles and all three currently qualified SQL
    combinations pass append, inverse and repeat. The restored 42/42
    SQL logical owner/cache streams match the independently frozen native
    initial File controls; related stale Rights and descriptor references
    refuse. MSSQL 8.5.1 qualification, arbitrary field membership/order
    and independently measured native same-stage inverse remain open.
  Typed EDT remains RED on both exact profiles at nested Cube membership;
  the installed model and writer rules and exact pending vendor adaptation
  scope are recorded in [nested EDT writer evidence](evidence/nested-eds-edt-writer-scope-20261203.md).
  [Host canonical EDS inventory](evidence/nested-eds-canonical-inventory-20261204.md)
  now resolves the complete standalone Table/Cube/DimensionTable graph on
  both native Coverage profiles and rejects inconsistent ownership. This
  does not substitute for the pending independently witnessed vendor codec.
  [EDS Form descriptor envelope](evidence/eds-form-envelope-20261204.md)
  binds actual declared Table and Cube owners in the source compiler and
  uses an independently verified direct record; the raw public CF witness
  and both-profile 118-test metadata-model run pass. Both profiles also
  pass the complete own Table/Cube Form XML/CF/XML inverse including
  ConfigDumpInfo and correct nested paths. DimensionTable's
  envelope remains open; all 12 File/PostgreSQL/MSSQL XML/CF
  first-publication combinations on both profiles pass with the bound
  service plan, exact source and repeat. Retained Table/Cube managed Form
  membership, descriptor/body edits and omissions now pass all 12 initial
  and retained cycles (84 directed states, 56 live SQL) on both profiles
  and initial ingress routes, with complete source inverse, unchanged
  schema/nonservice rows, exact Registry and inverse cache census, and
  unchanged repeat. Exact default-role/native service ordering and
  DimensionTable remain open under the managed external-source Form
  requirement.
  Existing Role Rights now have closed descriptor/target graph validation,
  native dependent field denial projection and guarded source readback.
  [Planner evidence](evidence/existing-role-rights-20261203.md),
  [source intake](evidence/existing-role-source-intake-20261203.md) and
  [stage guard](evidence/role-stage-source-guard-20261203.md) cover both
  profiles; the [exact File donor replay](evidence/role-existing-file-replay-plan-20261203.md)
  passed the exact 8.3.27.2214 donor case (17/17 service payloads and complete
  stage promotion); the exact 8.5.1.1529 File donor replay now also passed all
  nine commands on the same sealed binary, preserving the 15 GiB reserve.
  The [own File CLI lifecycle](evidence/role-existing-file-cli-regression-20261203.md)
  passes both profiles, including unchanged data and malformed reference refusal.
  Native existing membership changes
  remain open in [the Role structural matrix](evidence/role-structural-oracle-plan-20261203.md).
  [First/last Role audit](evidence/role-registry-first-last-20261203.md)
  verifies exact first-state registry insert/remove reuse, complete reader
  compatibility and a 30-case plan including genuine role-free and retained
  absent-body preimages. Native existing application remains open.
  [Shared root leaf transition](evidence/root-leaf-registry-transition-20261203.md)
  verifies the entire native registry in both directions for 35/38 generated
  descriptor additions across 11 families and both Role control pairs.
  This proves the common class/record transformation; same-stage security,
  service and backend admission remain open.
  [Stored-root/stage binding](evidence/root-registry-staged-binding-20261203.md)
  verifies complete descriptor ASTs and six independent native control
  pairs with exact retained bodies, explicit Role/WebSocket obligations,
  root default-property differentiation, and both exact own File stages.
  No production security or runtime publication is admitted by projection.
  [Retained leaf and ordered default Role projection](evidence/retained-role-lifecycle-20261204.md)
  keeps identity and registry neighbours for rename and distinguishes
  optional Rights body addition/removal from root membership. The separate
  Role security and WebSocket runtime obligations remain explicit.
  [Existing Role lifecycle publication](evidence/existing-role-lifecycle-publication-20261204.md)
  binds no-assigned-user Role membership, optional Rights and default-role
  stages through the actual locked File path and both SQL planners; 16
  backend-plan transitions across the two profiles and the real File
  removal/restoration regression pass. The completed live own SQL matrix
  adds 16/16 cases (MSSQL/PG, both profiles; retained rename, remove last,
  add first with Rights, retained Rights edit) and 974 successful steps,
  with exact inverse/repeat and verified cleanup. The expanded 48-case
  cohort passed 44 initially; the four retained Rights omission failures
  were corrected and all four sealed MSSQL retests pass. Thus 64/64
  specified no-assigned-user SQL cases have successful receipts across
  checkpoints. The
  [populated Role File controls](evidence/retained-role-runtime-users-20261204.md)
  prove descriptive edits with assigned users, without changing any rights
  body or user assignment; all eight directions were replayed on clean
  `541148c9` with the counts-only comparator and immediate cleanup. The
  MSSQL 8.5.1 assigned-user control then confirmed ordinary runtime user
  provisioning and complete preservation on a descriptive-apply refusal;
  the isolated descriptor route now has a passing two-profile regression.
  Explicit equal-default Rights now compile and publish on all three
  backends and both profiles; the same sealed build independently verifies
  actual allowed/denied Read/View outcomes in four authenticated File
  controls and all four no-user SQL initial cycles, with cleanup.
  [Retained assigned-user Rights](evidence/retained-role-assigned-rights-20261205.md)
  now passes all four actual authenticated File controls (eight forward/
  inverse publications, both profiles) with exact unchanged security and
  nonservice data. The shared stable-assignment route and SQL Server
  transaction-sealed security preservation pass all four no-user SQL
  Rights cycles on the corrected candidate. Actual populated-user SQL,
  assignment-changing membership/default transitions, independent
  same-stage reference and complete family matrix remain open.
  [Existing Style membership and body lifecycle](evidence/existing-style-membership-20261204.md)
  now binds typed Style additions/removals through the shared root leaf
  transaction, with both exact File profile cycles, sixteen SQL plan
  transitions and inverse native registry projection. Same-stage native
  and live SQL proofs remain open.
  [Existing CommonTemplate lifecycle](evidence/existing-common-template-native-scope-20261204.md)
  binds the typed root resource's optional body and membership, including
  graphical, DCS and spreadsheet File cycles and twelve SQL plan
  transitions. Live SQL and native same-stage membership remain open.
  [Existing CommonPicture lifecycle](evidence/existing-common-picture-membership-20261204.md)
  reuses the common optional-body registry proof, validates the measured
  native transparency variants, and proves actual File cycles and both
  SQL plans. Exact 1529 same-stage native and live SQL execution remain open.
  [Existing CommonModule lifecycle](evidence/existing-common-module-membership-20261204.md)
  binds optional code bodies and retained or first/last descriptor changes
  through the same root registry projection. Six compact native-preimage
  File cycles are logically exact and sixteen SQL plans pass; live SQL
  and independent native same-stage measurement remain open.
  [Report-owned Template and MainDataCompositionSchema](evidence/existing-owned-report-schema-20261204.md)
  extends ordered registry edits to retained owner subtrees; the four
  native-preimage File cycles match complete native registry/HelpProps and
  physical table data/definitions, with four SQL/portable plans passing.
  The measured Report pair also passes all four own-only live MSSQL/PG
  backend/profile cases (eight directed states, 36 exact frozen service
  comparisons, source/CDI inverse and repeat with verified cleanup).
  Other arbitrary owner variants and mixed security/structural scopes are open.
  [Catalog/Document-owned Template publication](evidence/physical-owned-template-membership-20261204.md)
  shares the ordered direct-member registry proof with Report/DataProcessor,
  without touching physical owner data or HelpProps. First publication and
  membership/body changes on both File profiles and twelve directed SQL
  planner transitions are covered. Two compact native-preimage File cycles
  preserve every unrelated physical table, HelpProps and inverse registry
  payload; compressed representation and same-stage native/live SQL proofs,
  as well as other owners, remain open.
  [All reference-owner Template families](evidence/wide-owned-template-membership-20261204.md)
  extend the existing registry proof to Enum, ExchangePlan, all three charts,
  BusinessProcess and Task including actual first/retained File XML lifecycle
  on both profiles. The mixed non-distributed exchange-plan route binds its
  complete node census and physical absence of configuration registrations;
  four compact native-preimage File cycles now pass all 48 commands and
  logical checks after correction of the canonical FunctionalOption
  reference graph (the compressed inverse registry is still different).
  Real distributed registrations, live SQL, independent native same-stage
  evidence and other structural/runtime families remain open.
  [Existing CommonForm lifecycle](evidence/existing-common-form-lifecycle-20261204.md)
  binds common-form membership, retained flags and presentations, managed
  optional bodies, complete registry and exact active HelpProps/Synonyms
  to the portable and SQL Server plans on both profiles. The real File
  cycles and offline SQL plans pass; the full own SQL CommonForm selector
  now passes 24/24 live MSSQL/PG cases across both exact profiles (both
  composition and presentation cohorts, explicit inverse FunctionalOption
  cache and no-op repeat checks). Independent same-stage native comparison,
  ordinary/unmeasured body and Help assets remain open.
  The [Catalog/Document managed Form lifecycle](evidence/existing-owned-managed-form-lifecycle-20261204.md)
  passed all twelve frozen File stage comparisons and fourteen own-only live
  PostgreSQL states across both profiles; the complete integrated SQL binder
  suite passed 24/24, including [held Node relation census](evidence/retained-node-relation-preimage-20261204.md).
  [Expanded managed Form matrix](evidence/expanded-owned-form-sql-matrix-preflight-20261204.md)
  now passes all 18 measured managed Form family classes / 21 individual
  owners: File 420/420 owner scores, live MSSQL and PostgreSQL on both exact
  profiles 840/840 owner scores plus 84/84 unchanged-preimage refusals.
  The additional no-default EDS Table/Cube managed Form cohort now passes
  the independent 12-cycle initial/retained matrix above. DimensionTable,
  other layouts/role variants, distributed registration and mixed structural
  stages remain separate acceptance scopes.
  - [ ] Retained distributed registration row transition: shared typed census,
    historical file-list and node-pair decision; atomic File/PG/MSSQL
    publication and exact recovery; actual positive and refusal cases on
    both exact profiles, without platform commands (#817).
    Both File profiles pass; the corrected clean `1f2ecdccf` binary also
    passes all four MSSQL/PostgreSQL combinations for retained registration
    add, inverse, recovery, marked-node refusal and no-op repeat, including
    unchanged unrelated historical rows. Broader acceptance and mixed
    stages remain separate.
    [Evidence](evidence/retained-distributed-registration-20261204.md).
  - [ ] Compose complete retained descriptor-only display changes with the
    locked empty/live distributed registration decision, including populated
    user and application data preservation. Verify File, PostgreSQL and
    MSSQL on both profiles, including inverse and repeat (#817).
    [Both-profile actual populated File replay](evidence/distributed-descriptor-display-20261204.md)
    has 8/8 complete directed cases (including the isolated controls), exact
    source identities, nonservice rows/index verification and repeat; live
    remote and SQL cases still require execution.
  [Retained EventSubscription](evidence/retained-event-subscription-20261204.md)
  fixes the complete descriptor source overlay and ordinary portable
  publication on both exact File profiles; the native existing reference,
  PostgreSQL live execution and MSSQL admission remain open. The expanded
  native lifecycle plan also includes the retained event edit.
  [SQL projection and sealed File replay](evidence/retained-registry-sql-projection-20261204.md)
  binds the common retained-leaf transition to the MSSQL complete snapshot
  and ordinary cache epoch, checks PostgreSQL locked-context planning,
  and confirms 15/19 strict File cases on a sealed build. Native/live SQL
  publication, exact 1529 SQL capability declaration, and the two unresolved
  property families remain open.
  The [same-stage SQL oracle plan](evidence/retained-registry-sql-oracle-plan-20261204.md)
  validates the 38 retained property cases and physical comparison format;
  it captures paired native/own cloned stages and reverse own XML imports
  without creating SQL files outside F. Live execution remains open.
  [Ordinary registry-only membership](evidence/existing-registry-membership-20261204.md)
  adds shared insertion/removal admission and exact SQL row binding,
  passes both File CLI profiles and four synthetic SQL/portable stage
  snapshots. Four isolated native File and eight cloned SQL cases are
  now planned; native/live reference verification remains open.
  The [own-only SQL registry preflight](evidence/own-retained-registry-sql-preflight-20261204.md)
  covers the 19 retained property and four membership profile cases on
  both SQL backends (46 planned), including complete ConfigDumpInfo identity
  census and exact inverse; executes no platform source operations. The
  first EventSubscription pair passed on 8.3.27.2214 after reserve recovery;
  the subsequent sealed matrix is 44/46 actual SQL cases: both PostgreSQL
  profiles and MSSQL 8.3.27 all pass, MSSQL 8.5.1 first/last PaletteColor
  membership refuses with exact preimage because staging retains the old
  feature-version row. File is 23/23 logical with complete identity census,
  19/23 strict raw inverse; the four membership inverses are inflated-exact.
  The shared feature-version staging correction and targeted clean
  `0c8b470d5` MSSQL replay subsequently passed 5/5, including both failed
  cases, both 8.3.27 membership regressions and retained PaletteColor;
  all five ConfigDumpInfo and packed/inflated registry proofs are exact.
  Other #817 scopes and final same-build full acceptance remain open.
  [Immediate scratch cleanup evidence](evidence/immediate-disposable-scratch-cleanup-20261204.md)
  proves per-case cleanup on both SQL backends and on a safe refusal, while
  retaining compact independently verifiable source and physical receipts.
  Preserve descriptor UUIDs through source-level top-level path renames and
  retain unchanged physical bodies using base source evidence before the
  existing-stage lifecycle planner. See [identity moves](design-source-identity-moves.md)
  and [both-profile source/CF/File stage evidence](evidence/source-identity-moves-20261203.md).
  Bind the ordered Configuration default Role references and redundant
  first UUID in first/source-stage compilation, preserving all unrelated
  properties and rejecting ambiguous source identities. See [default Role
  design](design-configuration-default-roles.md).
  Existing Style body changes have [typed admission and both File CLI proofs](evidence/existing-style-copy-admission-20261203.md),
  including exact retained dependency and selected SQL guard; same-stage
  native and actual SQL execution remain open.
  [Retained root resources and owned Templates](evidence/retained-resource-body-lifecycle-20261204.md)
  measure the mixed four-family root cohort and all eleven supported owned
  Template parent families. The sealed omission correction passes 36/36
  File, 36/36 PostgreSQL and 18/18 MSSQL owned-Template directed states on
  both exact profiles. The final restoration correction on sealed
  `3be9c8135` completes the **108/108** own-only directed states on the
  same executable: File, PostgreSQL and MSSQL (36 each), including mixed
  root lifecycle and the eleven owned Template families on both exact
  profiles, with 10 unchanged-preimage negative controls and 1834 steps.
  Every SQL candidate is dropped immediately and all disposable source
  trees are removed; no native source operation is used.
  Existing ScheduledJob lifecycle remains open: exact independent native
  first controls isolate the descriptor and runtime-instance differences.
  [Existing job oracle scope](evidence/existing-scheduled-job-oracle-scope-20261203.md)
  binds the next same-stage measurement, including user-edited runtime data.
  [Own SQL schedule-body lifecycle](evidence/retained-scheduled-job-publication-20261204.md)
  now passes all four backend/profile combinations and 20 directed stages
  (replace, remove, re-add, off and on), with rollback/recovery, exact
  source, repeat, populated runtime preservation and verified cleanup.
  Empty IntegrationService: [native Coverage relation contract](evidence/initial-integration-service-20261203.md);
  three exact schema layouts from four frozen native postimages and portable
  proof, standalone/multiple/channel and live backend acceptance remain open.
  AccumulationRegister: [initial movement and aggregate relations](evidence/initial-accumulation-registers-20261203.md);
  32 exact native planner/own File cases, independent correction review
  approved; live SQL, unmeasured valid shared-index/splitting combination
  and complete-family acceptance remain open.
  [Integrated initial-family replay](evidence/integrated-initial-families-fe2baae4.md):
  198 exact saved native stages, and all four full Coverage stages now advance
  through both register families to the next chart-family boundary.
  Later [full combined Coverage first-publication evidence](../../../docs/apply/evidence/native-free-coverage-first-publication-20261203.md)
  remeasures all 12 XML/CF × two exact platform × three backend cycles with
  every input source file byte-identical and all 17 service/schema facts
  matching. Remaining direct SQL and derived-state differences are recorded;
  arbitrary existing-state changes and full family acceptance remain open.
- [ ] 6b1. Implement first publication of configuration-generated
  application records, starting with measured empty and ordered nonempty
  enumerations. Bind them to the shared typed table definitions and all
  corresponding registry/cache facts. Consume and verify exact rows in
  File/PostgreSQL/MSSQL, including unchanged exact recovery and rejection
  of missing/extra/changed data or physical identities; keep legacy
  empty-table checks. See [initial seed design](design-initial-seeded-relations.md).
  - [x] Existing Enum value-order publication: raw permutation proof, bound
    initial and resulting typed ordinal rows, Registry/XDTO, physical
    preimage and atomic write/recovery on File, PostgreSQL and MSSQL on both
    exact profiles. [Design](design-existing-enum-order.md).
    Shared projection and real File cycles on both profiles (including stale
    row refusal and inverse) verified in [evidence](evidence/existing-enum-order-20261204.md).
    The PostgreSQL locked ordinal executor and exact recovery passed both
    profiles in [live evidence](evidence/existing-enum-order-postgres-20261204.md).
    MSSQL locked ordinal publication and transaction-sealed exact recovery
    pass both profiles in [live evidence](evidence/existing-enum-order-mssql-20261204.md).
    The strengthened File test restores the exact transactional backup in
    a fresh disposable database and replays the original pending stage.
    All six backend/profile permutations, recovery, inverse and repeat
    controls are verified; the complete parent family remains open.
  - [ ] Existing Enum value membership addition and removal, including
    generated ordinal rows, identity and reference migration, Registry/XDTO,
    retained metadata dependencies and exact backend recovery; compose with
    arbitrary qualified mixed descriptor changes. Prove independently on
    both profiles and all three backends.
    - [x] Isolated additive membership: shared empty-owner and mixed inventory
      projections, live insertion into a populated order, exact typed rows,
      Registry/XDTO and backend recovery. Both SQL recovery routes refuse
      subsequent reference creation; all six populated backend/profile
      combinations passed.
      [Evidence](evidence/existing-enum-membership-20261205.md).
    - [x] Shared retained reduction projection and File reference conversion
      on both profiles; cover primitive/typed-reference and generic-reference
      field layouts, exact previous-generation recovery, and repair retained
      composite Constant compilation and CF/XML roundtrip.
      [Evidence](evidence/existing-enum-reduction-file-20261205.md).
    - [x] PostgreSQL typed reference reduction with actual matched and
      unmatched application records, exact resident generation recovery
      and finalization, same-count replacement without matches, and
      recovery-downgrade refusal on both profiles.
      [Evidence](evidence/existing-enum-reduction-postgres-20261205.md).
    - [x] MSSQL typed reference migration in the authored populated
      Constants and Catalog cohort; exact allocated-generation and rowversion
      recovery, later-DML-safe finalization, no-match replacement and additive
      regression on both profiles.
      [Evidence](evidence/existing-enum-reduction-mssql-20261205.md).
    - [ ] Broader populated catalog, register, tabular-section and
      unique-key controls, arbitrary qualified mixed edits and independent
      same-stage measurements of retained reductions.
- [ ] 6b2. Add initial CommonPicture and TextDocument/BinaryData CommonTemplate
  generation in a mixed configuration with common and owned managed forms.
  First observe permanent valid-family refusals, extract the existing scalar
  payload codec into compiler-families with unchanged errors/bytes, then measure
  complete native 27/85 schema/DBNames/16SI/FILES/resource consequences before
  generating them. Prove owner binding, optional-body rules, corruption refusal,
  order controls and native-free candidate cycles. Other resource/template
  variants remain open; independent review is required.
  The implementation/correction has independent approval and the actual
  saved stages match CONFIG/schema/DBNames/32 SI on both profiles. The
  three empty-form export differences and fresh-create path are recorded
  in [integrated resource/locale proof](evidence/resource-cycle-and-file-locale.md);
  the full combined first-publication measurement now matches every source
  file, including managed-form and common-resource files. Complete resource
  lifecycle acceptance is still open.
- [ ] 6b3. Preserve the native default empty root AutoCommandBar on the
  measured managed-form shape; reproduce in generated Coverage on both
  XML profiles before changing the decoder. Re-run the mixed resource
  cycles and preserve old form corpus/baseline behavior.
- [ ] 6b4. Admit the measured descriptor-only registry families through the
  common first planner; preserve all unchanged cache/schema facts and reject
  unmeasured child/body/dependency variants. See [registry-only design](design-registry-only-families.md).
  Independent review approved the layout-bound implementation. Four original
  and two legacy/modern native controls match schema/name/registry/cache facts;
  combined live first-publication now succeeds on all six backend/profile
  pairs from both XML and CF, as recorded above; unmeasured variants remain open.
- [ ] 6c. Remove implementation size/count ceilings from normal CAS export and
  extension staging, including image materialization, manifest/identity,
  selected SQL capture, registry lookup and generated staging SQL. Reuse the
  shared complete stream/manifest validation, preserve cancellation, actual
  field/wire bounds, source guards and transactions, and report allocation or
  representability failure explicitly. Keep separately selected caller-bounded
  compatibility policies out of normal routes. Prove former boundaries and
  unchanged corruption/refusal behavior; obtain independent review.
- [x] 6c1. Remove the enumerated CAS payload/image/manifest/count/SQL quotas,
  preserve explicit bounded APIs and eliminate infallible sort scratch from
  the expanded path. Evidence: [CAS size policy](evidence/cas-production-size-policy.md).
  Independent review approved the corrected allocator regression and unchanged
  output bytes. The integrated core/CAS suites passed 272 tests. Remaining
  per-value/core/compiler/intake policies keep parent task 6c open.
- [ ] 6d. Classify and propagate explicit source resource policy through compiler,
  overlay, patch/outcomes and graph; preserve bounded compatibility/serde and
  native representation semantics. Approve the exact source-intake/CF-output
  seams before production work. Prove real dispatcher, payload, count and
  per-value boundaries plus collision/corruption/cancel/overflow refusals.
  Proposal: [compiler resource policy](design-compiler-resource-policy.md).
  Public slices: [intake/publication B](design-compiler-resource-public-intake.md).
  B1 component evidence: [normal CF-load Source intake](evidence/cf-load-source-resource-policy.md).
- [ ] 6d-B2.3. Select the reviewed Source stage resource policy in ordinary
  main base-free database imports (File/PostgreSQL shared planner and MSSQL
  bulk stage). Prove the real high-expansion TextDocument path with strict
  stage verification, complete packed/decoded readback and unchanged
  refusal controls; prove live owned SQL separately.
  [B2.3 evidence](evidence/main-base-free-source-policy-b23-20261203.md):
  both runtime File import/apply/export/repeat and MSSQL bulk script-only
  tests pass; live SQL acceptance remains open.
- [ ] 6d-B2.4. Carry the same explicit Source resource policy through the
  ordinary existing main-configuration XML stage, including its offline
  compiler, native CF reconstruction/repack/readback and exact verification.
  Prove the changed high-expansion TextDocument and a subsequent edit over
  that high-expansion published base on both platforms, with malformed-input
  refusal unchanged. Keep explicit compatibility callers bounded.
  [Existing source RED](evidence/existing-template-source-policy-red-20261203.md).
  [CF component proof](evidence/cf-repack-source-policy-b24-20261203.md):
  checked Format15/16 reading/repack and database-row reconstruction pass.
  [Typed existing Template admission](evidence/existing-template-copy-admission-20261203.md)
  now closes the additional apply refusal. The full File test passes on both
  exact profiles: two successive large body edits each import, preserve
  stage and backup on malformed input, apply, export exact bytes and repeat.
  Live SQL and the remaining general source compiler acceptance stay open.
- [ ] 6d-B2.5. Carry explicit Source resources through the module-only
  existing-main overlay, including exact retained body/header accounting
  and checked native module/versions packing. Prove an independent module
  edit over a previously published high-expansion resource on both exact
  runtimes; the unrelated resource and its native stored bytes are preserved.
  Keep compatibility and other format routes separate.
  [Module overlay evidence](evidence/main-source-overlay-b25-20261203.md):
  both profile File cycles now pass, with exact native-frame and version
  control tests. Live SQL and specialized full compiler acceptance stay open.
- [ ] 6d-B2.6. Select explicit Source resources in ordinary main CF load
  over a positively identified main archive and in normal configuration
  save on File/PostgreSQL/MSSQL. Prove retained high-expansion rows, native
  framing and failure atomicity; keep bounded external/research and explicit
  compatibility routes unaffected. [Direct CF-load evidence](evidence/public-cf-load-main-source-policy-20261203.md)
  passes generated Format15/16 carrier checks, whole row and source roundtrip
  and native archive kind witnesses. [Config-save evidence](evidence/public-config-save-source-policy-20261203.md)
  covers the two exact File runtime profiles; live SQL, remaining resource
  frontiers and the full integration gate stay open.
- [ ] 6d-B2.7. Remove the inherited scalar text compatibility quota from
  the explicit Source Configuration property writer, including localized
  text and permission descriptions, and render the existing native tuple
  through the checked sink instead of unchecked large intermediate strings.
  Preserve exact bounded API, value/reference/identifier semantics and
  cancellation; prove component and public cycle boundaries.
  [Configuration text lifecycle evidence](evidence/configuration-source-text-lifecycle-20261203.md):
  component and both File runtime cycles now pass including the exact raw
  existing-state property and publication proofs. Other source allocation
  frontiers, native length acceptance and live SQL remain open.
  Complete the measured scalar configuration information (Version, Vendor,
  UpdateCatalogAddress) existing source/exclusive route using the same
  root-bound property evidence. [Scalar information design](design-configuration-root-information.md)
  and [File evidence](evidence/configuration-root-information-20261203.md)
  pass both exact runtime profiles; live SQL and independent native
  existing-stage measurement remain open.
- [ ] 6d-B2.8. Propagate explicit Source policy through the existing
  SpreadsheetDocument template stage, including complete retained metadata
  and MOXCEL body decode, source compile/readback and unchanged-language
  patch. Remove the inherited eight-MiB patch and compatibility expansion
  quotas only from this Source route. Validate exact old flag retention,
  changed settings, complete malformed-stream and cancellation refusals;
  keep explicit bounded template APIs and the separate MOXCEL grammar
  resource/representation frontiers. Both public File profiles now pass
  52/52 CLI steps, large source/readback, raw active proof and backup replay
  in [sealed live evidence](evidence/spreadsheet-source-file-harness-20261205.md).
  Actual public PG/MSSQL high-expansion cycles remain part of acceptance.
  [Local source/stage evidence](evidence/spreadsheet-source-policy-b28-20261204.md).
- [x] 6e. Implement an efficient fallible ordered V8 interval index preserving
  existing claim/overlap diagnostics and fragmented-container performance.
  The verified fallible AVL arena preserves stable overlap diagnostics and
  uses checked reservations. Both formats and policies passed 45 tests and
  independent review; measured fragmented indexing improved 21–24%.
  Evidence: [fallible V8 claims](evidence/v8-fallible-claim-index.md).
- [ ] 6f. Implement HelpSearch file codecs, initial document extraction and
  language-specific native lexical semantics. Bind document fingerprints to
  staged help version identities, validate complete range/varint structure,
  compare actual native Docs/Vocabulary/Postings, preserve the partial update
  and transaction/recovery boundaries, and prove search behavior without
  the platform. Empty-index generation and first publication of literal
  document indexes are implemented; all 16 current/historical Coverage indexes
  matched byte-for-byte on both profiles and database collations. See
  [initial HelpSearch publication](evidence/help-search-initial-publication-20261203.md).
  Existing master invalidation is implemented in the portable plan; four real
  native-free File stage publications and repeat/recovery matched all 24
  inflated master streams: [evidence](evidence/help-search-existing-publication-20261203.md).
  Native linguistic expansion, additional Help owners, process locales,
  per-shard/index lifecycle, wide incremental and SQL backend acceptance
  remain open.
- [ ] 8a. Run create → import/load → apply → export → modify → apply →
  export → repeat on disposable File/PostgreSQL/MSSQL bases for 8.3.27
  and 8.5.1, with candidate PATH excluding native tools. Check schema,
  service data, preserved application records and failed/stale plans.
  Keep immutable manifests and exact binary/source provenance on F:.
  Depends on 4b, 5b, 6a and 6b.
- [x] 8-reset. Native-free main `config reset` on File, PostgreSQL and
  MSSQL (#817): discard the complete prepared stage only, prove retained
  rows and no-op repeat on both profiles, reject unfinished state and
  unsupported scopes. [Design](design-portable-config-reset.md).
  [Native and candidate evidence](evidence/native-config-reset-20261203.md):
  18 native and 18 reviewed own cases, plus twelve SQL refusal/rollback
  readbacks including exact staged physical-part-length admission.
- [ ] 7a. Complete native File locale creation/roundtrip. The explicit
  `en_US_POSIX` initializer now passes the two-profile own creation tests.
  Actual physical `en_US` initialization and the full associated index
  codec remain open; distinguish the native root locale from the service
  row and never claim parity for the relabeled POSIX seed. See
  [locale proof](evidence/resource-cycle-and-file-locale.md).
- [x] 6-fo. Retained FunctionalOption Content and complete inverse visibility
  cache (#817), including simultaneous CommonForm removal, all three held
  backend routes and both exact platform profiles. Preserve all other
  fields/data/services and prove drift/stale/unbound refusal, inverse and
  repeat. [Design](design-retained-functional-option-content.md).
- [x] 6-fo-store. Existing FunctionalOption membership and Location changes
  with held, exact Boolean Constant/InformationRegister-resource location
  proof; preserve all store rows and physical definitions, reconcile first/
  last inverse-cache membership, reject stale references and unsafe drift;
  prove own-only lifecycle across File/PostgreSQL/MSSQL on both profiles.
  [Design](design-functional-option-membership-location.md).
- [x] 6-fo-order. Prove exact retained PrivilegedGetMode and same-family
  option permutation in the root descriptor, SI and complete inverse
  cache, on all three backends and both exact profiles. Both File and all
  four SQL combinations pass privilege/order/inverse and repeat with
  immediate scratch cleanup. [Evidence](evidence/functional-option-native-domain-order-20261204.md).
- [x] 6-fo-programmatic. Bind measured direct Catalog.Attribute Boolean
  visibility locations and exact scalar programmatic no-Content locations
  for first and retained publication, preserving physical store state and
  refusing unproved type/location combinations.
  Both File profiles, four own-only SQL programmatic/Catalog cases with
  populated data and the typed scalar planner tests pass (both profiles).
  [Evidence](evidence/functional-option-native-domain-order-20261204.md).
  [Design](design-functional-option-order-privilege-programmatic.md).
- [ ] 9a. Run affected tests, staged corpus/policy guards and required CI;
  obtain independent review and audit the full objective against the
  manifests from 8a before closing any parent task or #817.
  Intermediate integrated checkpoints: [39-step CI and fresh SQL cycles](evidence/integrated-verification-1409.md)
  and [43-step CI / 32 observed candidate cases](evidence/integrated-verification-37ce.md),
  [3617 affected tests and fresh own-only live proof](evidence/integrated-verification-b958.md).
  This does not complete the full backend/data/family acceptance matrix.
