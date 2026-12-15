# Tasks — #817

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
- [ ] 7. Inventory and implement remaining native command families and options;
  a recorded unsupported command remains open acceptance work.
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

- [ ] 3a. In `crates/ibcmd-config-apply/src/`, model an uninitialized active
  configuration explicitly, retaining complete row preconditions. Test an
  empty Config, missing versions in a nonempty Config, stale stage and
  interrupted schema state. Do not synthesize an active generation.
- [ ] 3b. Extract the configuration/service/schema snapshot and typed
  mutations from `mssql_config_apply` and `ibcmd-restructure-engine`.
  Existing MSSQL admission, row headers and recovery tests must still pass.
  Depends on 3a.
  - [x] 3b-first (#866). Implement the bounded shared first-publication plan
    for Languages, CommonModules and simple Catalog/Document roots, with
    typed cache and schema output, complete snapshot checks and explicit
    preservation/refusals. [Pure verification](evidence/portable-first-plan-866-20261206.md).
    This does not complete the parent executor, migration or recovery tasks.
- [ ] 4a. Extend `crates/ibcmd-filedb/src/` with general table records and
  schema mutations needed by service and application tables, joining
  CONFIG-family changes in the same locked, verified private generation.
  Tests must cover mixed table writes, indexes, growth, table creation and
  rollback after a later failure, preserving unrelated data and backup.
- [ ] 4b. Connect the typed apply plan to File in `src/dropin/apply.rs` and
  `src/dropin/mod.rs`. Check source snapshots under the writer lock, publish
  all changes once and verify service/schema state. Depends on 3b and 4a.
- [ ] 5a. In `crates/ibcmd-restructure/src/`, render PostgreSQL DDL from the
  existing typed physical table model, without translating T-SQL. Test
  every represented column/index type, quoting, defaults and unsupported
  cases. No platform process and no new external dependency.
- [ ] 5b. Add a PostgreSQL snapshot and transaction executor in
  `crates/ibcmd-config-apply/src/` and connect `src/postgres_infobase.rs`
  / `src/dropin/apply.rs`. Read and write on one connection, lock/check
  preimages before mutations, run typed DDL/data/service changes and
  postconditions before commit. Depends on 3b and 5a.
- [ ] 6a. Bootstrap real MSSQL first apply from an empty own-created base
  in `crates/ibcmd-config-apply/src/`, including schema, names, service
  caches and initial registrations. Reproduce the saved seven-row failing
  case first, then prove first apply and repeat without native tools.
  Depends on 3a; share semantics with 3b rather than inventing SQL-only rules.
- [ ] 6b. Replace the remaining measured-class admission gaps required by
  the complete cycle. Add coverage variants before fixes for mismatches
  originating in typical configurations. Preserve fail-closed validation
  for corrupt input; a supported valid input must be implemented.
- [x] 7a (#874). Expose native main `config export info/status/objects`
  on PostgreSQL with one protected read-only generation and exact physical
  read receipts, reusing the existing native output and selection contract.
  Both profiles passed synthetic and actual disposable PostgreSQL checks.
- [x] 7b (#877). Apply normal checked Source accounting to the complete CF
  database load; convert the measured native/own archived version inventories
  to strict complete database row inventories. Verify both profiles on
  small retained fixtures without platform tools, preservation on refusal,
  and actual File/PostgreSQL/MSSQL XML and CF roundtrips.
- [x] 7c (#879). Compose own create and first apply on MSSQLServer alongside
  File and PostgreSQL, pinning the actual target/profile and preserving the
  creation report on refusal. Complete acceptance on disposable real SQL bases.
- [x] 7d (#876). Reset the complete ordinary prepared main configuration
  using held File/SQL snapshots. Confirm unchanged retained data and
  postconditions before publication, including real SQL acceptance.
- [x] 7e (#875). Read the checked effective main configuration generation
  identifier on File, PostgreSQL and MSSQL without export or modification.
  Preserve complete physical admission and complete real SQL acceptance.
- [x] 7f (#882). Implement the documented declarative separator inventory on
  all three backends and both profiles with protected read-only admission,
  exact metadata identity and refusal tests. Native stdout serialization
  and wider state acceptance remain separate. [Design](design-data-separation-list.md).
  [Live SQL reader controls](evidence/sql-separator-reader-controls-882-20261208.md).
- [x] 7g (#880). Publish changes of existing ordinary modules on File and
  PostgreSQL with exact held snapshots and retained application records.
  Measured native counted-prefix inventory compatibility and live PostgreSQL
  acceptance on both profiles passed; further structural families remain.
  [Counted-prefix evidence](evidence/existing-module-native-counted-prefix-880-20261206.md).
- [x] 7h (#881). Stage selected existing module files on File and PostgreSQL
  without full-tree reconstruction, preserving unselected rows. Real
  PostgreSQL acceptance passed; other selected-owner families remain separate.
- [x] 7i (#885). Check read-only main metadata integrity on all storage types,
  preserving complete preparation and active state; reuse the existing typed
  graph and configuration snapshots. [Design](design-portable-config-check.md).
- [x] 7j (#890). Read active local extension registry with exact held
  snapshots and measured native output; 4/4 live SQL cells passed.
  [Design](design-local-extension-inventory-890.md).
- [ ] 7k (#884). Recover measured interrupted publication states; verify
  exact stage, schema and pending physical preimages. Bounded first File
  and PostgreSQL repair, settled SQL no-ops and own atomic SQL Server
  rollback do not complete recovery of persistent legacy SQL Server
  generations, other populated cohorts or later-phase acceptance.
- [x] 7l (#886). Publish declared Catalog/Document attributes and tabular
  members through one shared typed first plan on both profiles. Verify exact
  File XML/CF cycles and 4/4 live SQL cells with exact schema and row census.
  [Design](design-first-owner-members-886.md).
- [x] 7m (#888). Publish measured descriptor-only registry families with
  complete staged descriptor roundtrip and native root order, without
  changing application schema or other service payloads.
- [x] 7n (#889). Publish the measured initial Enumeration cohort with
  definition-bound typed generated rows. Verify actual File cycles on both
  profiles and 4/4 live SQL cells; further seed families and interrupted
  recovery remain distinct.
  [Design](design-first-enumeration-889.md).
  [Local evidence](evidence/initial-enumeration-889-20261206.md).
- [x] 7o (#891). Save the settled local active named CFE on File and SQL
  through exact reachable CAS and one held read snapshot, with no source
  writes. Verify native-free File and 4/4 live SQL; prepared states remain
  separate. [Design](design-active-extension-save-891.md).
- [x] 7p (#892). Publish measured DefinedType graphs and declared type
  usage for Catalog/Document consumers. Check complete service and
  physical state on both profiles, including 4/4 live SQL cells.
  [Design](design-initial-defined-type-892.md).
- [x] 7q (#896). Publish measured CommonPicture and scalar CommonTemplate
  descriptors and packed bodies with exact Source grammar, independent of
  standalone compatibility byte/ratio quotas. Verify File XML/CF and shared
  plans and 4/4 live SQL cells; other resource families/lifecycles remain open.
  [Design](design-first-common-resources-896.md).
- [x] 7r (#894). Publish measured initial Constant singleton records and
  FunctionalOption Boolean stores/content. Reuse the bound typed first
  plan and DefinedType dependencies; verify real File XML/CF and 4/4 live
  SQL postimages, keeping populated recovery acceptance separate.
  [Design](design-initial-constant-894.md).
  [Local evidence](evidence/initial-constant-894-20261206.md).
- [x] 7s (#895). Publish measured independent and single-recorder
  InformationRegister storage, dimensions/resources/attributes and generated
  service data through the shared first-publication plan on both profiles.
  4/4 live SQL cells passed in the measured recorder/period/filter scope.
  [Design](design-initial-information-register-895.md).
- [x] 7t (#897). Export the settled local active named PostgreSQL extension
  as a complete XML tree and ConfigDumpInfo, using the CAS and base reference
  graph from the same held snapshot and protected destination publication.
  Both dialects passed actual PostgreSQL named/bundle controls; wider
  extension states remain open.
  [Design](design-postgres-extension-export-897.md).

The scoped completions above correspond to the closed acceptance issues and
their live evidence in #878, #887, #893 and #899 (with #906 for the exact
MSSQL profile). The remaining wider lifecycle and backend tasks stay open.

- [x] 7u (#898). Complete settled File/PostgreSQL/MSSQL extension source bundles
  and the modern named File route using one held inventory and protected tree
  publication; keep 8.3.27 prepared named compatibility. Measured live SQL
  settled bundle/named export passed; wider prepared states remain open.
  [Design](design-extension-bundle-898.md).
- [x] 7v (#906). Admit exact 8.5.1.1529 MSSQL own ordinary existing-module
  publication through the complete portable plan and guarded transaction;
  retain the generic/native-parity profile boundary and nonordinary refusals.
  [Design](design-mssql-portable-existing-module-906.md).
- [x] 7w (#900). Publish admitted ordinary accumulation registers, their
  typed physical tables, recorder links and configuration service caches.
  Measured live SQL passed; unmeasured register layouts remain separate.
  [Design](design-initial-accumulation-register-900.md).
- [x] 7z (#901). Publish measured initial CommandGroup and CommonCommand
  metadata, properties and command module, with existing closed graph and
  physical publication guards. Real File XML/CF and measured live SQL passed;
  command help/interface/owned commands remain separate.
  [Design](design-initial-commands-901.md).
- [x] 7aa (#902). Implement a measured local active extension property
  update with bound prior-version stamps, complete settled CAS custody and
  one verified File/PostgreSQL/MSSQL mutation. Reject unclassified scope and
  lifecycle states. [Design](design-extension-update-902.md).
- [ ] 7ab (#903). Stage complete existing settled local extension bundles and
  named CFE through one bound File/SQL graph and verified atomic publication;
  retain active rows and all unrelated metadata. SQL staging accepted;
  first install and PostgreSQL activation remain distinct and open.
  [Design](design-extension-bundle-import-903.md).
- [x] 7ac (#907). Publish measured ordinary CommonAttribute descriptors, shared
  physical fields/indexes and XDTO properties through the closed first plan.
  Preserve explicit refusal of data separation and unsupported owner effects.
  [Design](design-initial-common-attributes-907.md).
- [ ] 7ad (#909). Activate the verified ordinary existing local extension stage
  without platform or RAS tools. Preserve unselected stages, exact CAS and
  registry identity and existing ordinary security properties. File and
  measured MSSQL live acceptance complete; PostgreSQL and other lifecycles open.
  [Design](design-existing-extension-apply-909.md).
- [ ] 7ae (#910). Establish physical system-schema/service lifecycle for
  declared independent/simultaneous separators. Strict declaration preflight
  is not actual publication. [Design](design-declared-separation-preflight-910.md).
- [x] 7af (#913). Own existing selected ordinary scalar CommonTemplate body
  staging and apply on all three backends and both profiles with complete
  descriptor, body, version, physical-preimage and source custody. File,
  live PostgreSQL and live MSSQL exact 27/1529 lifecycle confirmed for this
  bounded cohort, including held-offset correction with actual 0 and default
  offset controls; merged via #915 with 47/47 full local CI.
  [Design](design-selected-scalar-templates-913.md),
  [MSSQL evidence](evidence/live-mssql-selected-templates-913-20261206.md),
  [held clock evidence](evidence/mssql-stage-clock-913-20261207.md).
- [ ] 7ag (#911). Replace configuration support removal with an independently
  measured isolated support-only lifecycle, without guessing opaque vendor
  records. Historical mixed measurements are not acceptance.
- [x] 7ah (#914). Replace existing extension deletion with complete selected
  registry/CAS ownership, shared-digest, peer/application and repeat/rollback
  proof; do not infer deletion or garbage collection from unrelated snapshots.
  [Design](design-existing-extension-delete.md),
  [evidence](evidence/existing-extension-delete-914.md).
- [x] 7ai (#831). Serve the standalone ordinary CF `config export --file`
  route through the existing verified ordinary source writer and atomic
  directory custody. CFE/EPF/ERF and other CLI route combinations remain
  separate. [Design](design-offline-config-file-export.md).
- [x] 7aj (#831). Serve the standalone ordinary XML `config import --out`
  route through the base-free compiler, complete source verification and
  guarded no-clobber CF publication. Prove both supported dialects and
  refusal without source or File-context changes.
- [x] 7ak (#831). Serve standalone external EPF/ERF root XML
  `config import --out` with selected-source custody, complete independent
  reread and no-clobber publication on both supported dialects.
  External `config export --file` remains separate: the projected writer
  receipt and native sibling publication contract still need proof.
  [Evidence](evidence/standalone-external-import-out-20261207.md).
- [x] 7al (#831). Serve standalone local CFE `config export --file` for
  the measured self-contained root/Language/own CommonModule graph, with
  pre-admitted source paths, strict manifest, complete writer receipt and
  independent base-free graph validation on both dialects. Other CFE
  families and borrowed/unresolved main context remain separate.
  [Evidence](evidence/standalone-cfe-export-831-20261207.md).
- [x] 7am (#831). Serve standalone authored local CFE `config import --out`
  for the measured root/Language/own CommonModule source, with strict
  base-free compilation, complete readback and guarded no-clobber
  publication on both exact profiles. Context-dependent adoption and
  unmeasured MobilePlatformApplication remain separate.
  [Evidence](evidence/standalone-cfe-import-out-20261207.md).
- [x] 7an (#817). Consume the measured single existing populated Catalog
  bounded string plan on exact 2214/1529 PostgreSQL, with full resident
  generation custody, process/transaction undo, finalization, repeat and
  refusal evidence. [Design](design-existing-catalog-postgres.md),
  [evidence](evidence/existing-catalog-postgres-817-20261207.md).
  Other structural cohorts and universal host-crash recovery remain out
  of scope; this does not complete #817.
- [x] 7ao (#817). Publish an isolated permutation of existing EnumValue
  identities in a closed File database on 8.3.27.2214 and 8.5.1.1529.
  Verify the generated ordinal relation, Registry and XDTO, the previous
  generation backup, the inverse and the settled repeat.
  [Design](design-existing-file-enum-order.md).
  [Evidence](evidence/existing-file-enum-order.md).
- [ ] 7-role-rights (#817). Publish selected retained File Role Rights
  body edits on both exact profiles with locked security census and
  unchanged user assignments. [Design](design-file-retained-role-rights.md).
- [ ] 7-role-optional-rights (#817). Add and remove one optional Rights body
  of an unchanged existing File Role with a locked security census. Verify
  the exact body identity, unchanged assignments and effective authenticated
  Read/View before, after and on reversal on both supported profiles.
  [Design](design-file-retained-role-rights.md).
- [ ] 7ap (#817). Invalidate stale master HelpSearch entries in the measured
  selected existing File Help apply on both exact profiles, with atomic
  publication and retained document, shard, recovery and refusal evidence.
  [Design](design-file-help-index.md),
  [evidence](evidence/file-help-search-invalidation-817.md).
- [ ] 7aq (#817). Add one scalar value to an existing ordinary File Enum on
  8.3.27.2214 and 8.5.1.1529. Verify retained identity and records, exact
  generated ordinals and cache insertion, backup reopening and replay,
  settled repeat, and refusal before a File write.
  [Design](design-existing-file-enum-value-addition.md).
  [Evidence](evidence/existing-file-enum-value-addition.md).
- [ ] 7ar (#817). Add one direct reference to a retained Catalog in the
  measured existing File Catalog transition on both exact profiles.
  [Design](design-existing-file-catalog-reference.md).
  [Evidence](evidence/existing-file-catalog-reference.md).
- [x] 7at (#817). Apply and recover one retained PostgreSQL EnumValue
  permutation on 8.3.27.2214 and 8.5.1.1529. Verify exact ordinal and
  service rows, held physical identity, sealed inverse and drift refusal.
  [Evidence](evidence/postgres-existing-enum-order.md).
  [Design](design-postgres-existing-enum-order.md).
- [ ] 7au (#817). Roundtrip mixed primitive and reference Constant types in
  XML 2.20 and 2.21, with exact qualifier ownership and ordering.
  [Design](design-constant-xml-type-unions.md).
- [ ] 7av (#817). Transfer the verified 8.5.1.1529 SQL Server retained
  Catalog comment and additive string-field route. Verify exact physical
  allocation, records, recovery and refusal on a disposable database.
  [Design](design-mssql-retained-catalog-1529.md).
  [Evidence](evidence/mssql-retained-catalog-1529.md).
- [x] 7aw (#817). Reverse one retained last nullable String field in an
  existing external-source Table on File 8.3.27.2214 and 8.5.1.1529.
  Prove isolated descriptor and cache restoration, prior-image backup,
  unchanged physical storage and settled repeat, and refusal on drift.
  [Design](design-existing-eds-field-projection.md#inverse-of-one-retained-tail-field),
  [evidence](evidence/retained-eds-file-inverse-7aw.md).
- [x] 7ax (#817). Add and reverse one primary DataCompositionSchema
  Template in an existing Report on File 8.3.27.2214 and 8.5.1.1529.
  Bind the retained owner, exact descriptor/body and cache state, and
  verify prior-image recovery, unchanged physical storage and repeat.
  [Design](design-existing-file-report-main-schema.md),
  [evidence](evidence/retained-report-primary-schema-file-7ax.md).
- [x] 7ay (#817). Omit one retained Catalog TextDocument template body
  through whole-source MSSQL import and apply on 8.3.27.2214 and
  8.5.1.1529. Verify exact SQL rollback, retained metadata and application
  data, the prior-body artifact, export and settled repeat.
  [Design](design-mssql-retained-catalog-template-body-omission.md).
  [Evidence](evidence/mssql-retained-catalog-template-body-omission.md).
- [x] 7az (#817). Publish declared base ScheduledJob tables and predefined rows on both exact profiles.
  Verify the File and SQL adapters against the measured typed source and the unchanged repeat.
  [Design](design-first-scheduled-jobs.md).
  [Evidence](evidence/first-scheduled-jobs.md).
- [x] 7az.1 (#884). Restore a proved first publication with scheduled jobs.
  Verify stage restoration, exact seed ownership and refusal after text or binary drift.
- [x] 7ba (#817, #884). Publish the current node of one empty ordinary
  ExchangePlan on File 8.3.27.2214 and 8.5.1.1529. Verify the complete
  relation and seed, exact backup, settled repeat and refusal before write.
  [Design](design-first-empty-file-exchange-plan.md).
  [Evidence](evidence/first-empty-file-exchange-plan.md).
- [ ] 7-file-enum-value-removal (#817). Remove one retained File EnumValue
  on both exact profiles. Verify typed empty and Undefined conversion,
  unrelated values, physical indexes, exact staged backup and settled
  repeat. [Design](design-existing-file-enum-value-removal.md).
- [ ] 7bf (#817). Publish one retained SQL Server enumeration permutation on
  both exact builds. Verify the exact ordinal and cache postimages, unchanged
  schema and table identity, rehearsal, drift refusal and settled repeat.
  [Design](design-mssql-retained-enum-order.md).
  [Evidence](evidence/mssql-retained-enum-order.md).
- [ ] 7bf.1 (#884). Restore a committed retained MSSQL Enum permutation from
  a same-session seal via the built-in client. Verify the exact original
  stage and ordinals plus tamper, drift and repeated recovery refusals.
  [Design](design-mssql-retained-enum-recovery.md).
- [ ] 7bg (#817). Publish the isolated retained ExternalDataSource Table Field
  append on PostgreSQL 8.3.27.2214 and 8.5.1.1529. Verify the retained stage,
  descriptor and exact cached owner bytes on a disposable stage witness.
  [Design](design-postgres-retained-eds-field.md).
  [Evidence](evidence/postgres-retained-eds-field.md).
- [ ] 7bh (#817). Publish the compact first PostgreSQL ExternalDataSource CF
  cohort on 8.3.27.2214 and 8.5.1.1529. Verify schema, caches, exact
  source export, settled repeat and unchanged state after refusal.
  [Evidence](evidence/postgres-first-compact-eds-cf.md).
- [ ] 7-eds-function-xml-cf (#817, #435). Compile an ordinary source tree with
  inline ExternalDataSource functions to a standalone CF on 8.3.27.2214
  and 8.5.1.1529. Verify the exact owner row, whole source export and
  refusal of unclaimed fields before publication.
  [Design](design-first-eds-function-xml-cf.md).
- [ ] 7bi (#817). Publish the first isolated empty ExchangePlan on SQL Server
  8.3.27.2214 and 8.5.1.1529. Verify the full Node schema, exact
  server-assigned rowversion, cache postimages, repeat and refusal.
  [Evidence](evidence/mssql-first-empty-exchange-plan.md).
- [ ] 7bj (#817). Remove the measured trailing nullable String Field from a
  retained PostgreSQL ExternalDataSource Table on both exact builds. Verify
  restored Registry, XDTO, EDB and owner vector, retained relation identity,
  unchanged refusals and settled repeat.
  [Design](design-postgres-retained-eds-field-inverse.md).
- [x] 7bk (#914). Delete an existing ordinary local extension with no own
  physical tables via `infobase config extension delete --name=<name>` on File,
  PostgreSQL, and SQL Server without invoking native tools. Verify exact
  `_ExtensionsInfo` and `<prefix>__*` `ConfigCASSave` removal, unchanged
  `ConfigCAS` and peer rows, missing-extension refusal, and owned-storage
  refusal. [Design](design-existing-extension-delete.md).
- [ ] 8a. Run create → import/load → apply → export → modify → apply →
  export → repeat on disposable File/PostgreSQL/MSSQL bases for 8.3.27
  and 8.5.1, with candidate PATH excluding native tools. Check schema,
  service data, preserved application records and failed/stale plans.
  Keep immutable manifests and exact binary/source provenance on F:.
  Depends on 4b, 5b, 6a and 6b.
- [ ] 9a. Run affected tests, staged corpus/policy guards and required CI;
  obtain independent review and audit the full objective against the
  manifests from 8a before closing any parent task or #817.

- [x] 9b. #817. Verify the standalone nested ExternalDataSource descriptor
  route on both fixture profiles, including refusal before publication.
  The existing apply and retained-source gates stay independent.
  See the [round-trip results](evidence/bootstrap-eds-children-20261213.md).

- [x] 9c. #817. Verify a first standalone File application with multiple nested
  external sources against the independent service snapshots on both builds.
  See the [File service results](evidence/first-multiple-eds-file-20261213.md).

- [x] 9d. #817. Check the shared first-publication plan on disposable SQL
  targets and verify SQL service readback and repeat behavior.
  See the [SQL measurements](evidence/first-multiple-eds-sql-20261213.md).

- [ ] 7-common-form (#817). Verify the initial CommonForm descriptor,
  body inventory, complete managed envelope and service cache against
  the retained file fixture and the XML/CF first-application matrix.

- [x] 7-reimport (#817). Prove complete unchanged ordinary reimports,
  reject modified or incomplete stages, verify active readback and retry.
  `file_snapshot`, `catalog_existing_file` and `postgres_existing_protocol`
  check full reimports, repeated apply and preservation on refusal.
  `ordinary_service_refresh_` covers SQL service-only plans, including
  the initial CF placeholder pair. The wider apply matrix remains open.

- [x] 7-spreadsheet (#817). Validate and publish measured common spreadsheet
  templates and verify ordinary XML and CF cycles on both dialects.

- [x] 7-dcs (#817). Verify ordinary common DataCompositionSchema publication,
  malformed storage rejection, unchanged replay and both XML and CF routes.

- [x] 7-graphics (#817). Validate common graphical schemes and empty
  template descriptors on both dialects, reject malformed bodies and
  verify first publication and repeated application for XML and CF.

- [ ] 7-roles (#817). Verify the first application of declared roles with
  and without rights on both profiles. Exercise invalid rights and
  references, byte preservation, unchanged service rows and replay.

- [ ] 7-events (#817). Validate and publish first-application subscriptions on
  both profiles. Compare against a registry-only control, reject invalid
  bindings and measure the public fixture cohorts on all three backends.

- [ ] 7-register-commands (#817). Verify inline register commands against
  the field-only control and measure the full fixture paths independently on
  File, PostgreSQL and SQL Server.

- [x] Bind initial functional options to measured Boolean register resources and reject unrelated members, ambiguous locations and non-Boolean fields on both profiles.

- [ ] 7-owned-forms (#817). Verify first publication of managed catalog
  and document forms, including the legacy object-binding controls, on each backend.

- [x] 7. Verify ordinary initial catalog AdditionalIndexes with single, multiple, included-field and malformed controls on both profiles.

- [x] 7-styles (#817). Verify Style descriptors and declared bodies at initial publication, including malformed inputs, on both profiles.

- [ ] 7-plain-owners (#817). Exercise plain Report and DataProcessor
  publication and rejection controls on both profiles and check fixture
  imports and exports against the existing references.

- [x] 7-processor-sections (#1138). Verify empty and populated DataProcessor
  sections, member ownership, generated type pairs and refusal before
  publication on identity loss. Check the service rows and absence of extra
  tables, then import, apply and export both fill cases on File, PostgreSQL
  and SQL Server with 8.3.27 and 8.5.1. See [evidence](evidence/processor-sections-1138.md).

- [x] 7-process-sections (#1139). Check BusinessProcess section ownership,
  physical storage, generated types, XDTO and refusal before publication
  for damaged members. Import, apply and export both 1112 choice controls
  on File, PostgreSQL and SQL Server with 8.3.27 and 8.5.1.
  See [evidence](evidence/business-process-sections-1139.md).

- [ ] 7-service-owners (#1103). Verify the closed service descriptors,
  their rejection cases and the initial XML and CF cycles on each backend.

- [x] 7-chart-predefined-inputs (#1140). Reproduce both original
  control-1118-typed cases unchanged and establish their independent
  outcomes on 8.3.27 and 8.5.1. Add a separate consistent hierarchical
  control with a leaf type in the owner's domain.
- [x] 7-chart-predefined-rows (#1140). Bind the complete predefined tree
  to its chart, verify the physical records and exercise rejected assets
  before publication.
- [x] 7-chart-predefined-replay (#1140). Check first and repeated application,
  Chrc rows and export on File, SQL Server and PostgreSQL for both profiles.
  Read the hierarchy and value types through COM on the File controls.
