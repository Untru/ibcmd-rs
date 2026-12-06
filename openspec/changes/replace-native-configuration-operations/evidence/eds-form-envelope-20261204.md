# EDS Table/Cube Form envelope source and independent CF census (#817)

## Failing-first descriptor and owner binding

The generated closed-source regression
`eds_separate_form_envelope_binds_the_actual_declaring_owner` originally
failed on the first Table Form with `no form wrapper for owner folder
ExternalDataSources`. The adapter had used the first folder, not the
separate Form's declaring Table or Cube. Both source profiles now use the
closed identity index, the exact descriptor/folder path, and uniquely
declared standalone child references from the source and owner XML. Missing
or ambiguous declarations, stale identities, wrong owner collection,
and an unrepresented extended presentation refuse. The direct envelope
uses the existing common Form record revision appropriate to the storage
profile; the compiler does not introduce another numeric layout.

The independent MIT-licensed v8unpack source pinned at
[`deba8926fab78f67b8c362c010397a38967a2820`](https://github.com/saby-integration/v8unpack/tree/deba8926fab78f67b8c362c010397a38967a2820)
selects `Form0` for both
[ExternalDataSourceTableForm](https://github.com/saby-integration/v8unpack/blob/deba8926fab78f67b8c362c010397a38967a2820/src/v8unpack/MetaDataObject/ExternalDataSourceTableForm.py)
and [ExternalDataSourceCubeForm](https://github.com/saby-integration/v8unpack/blob/deba8926fab78f67b8c362c010397a38967a2820/src/v8unpack/MetaDataObject/ExternalDataSourceCubeForm.py),
in contrast to `Form1` for Catalog. Its
[shared Form hierarchy](https://github.com/saby-integration/v8unpack/blob/deba8926fab78f67b8c362c010397a38967a2820/src/v8unpack/MetaDataObject/Form/__init__.py)
distinguishes the two payload positions. This is corroborated by a real
public CF, not inferred from family names.

## Independent read-only public CF witness

All four public test CFs at the pinned upstream commit were read in memory,
bound to the Git blob SHA-1 and byte length, and inspected using our own
packed archive reader and existing typed EDS owner/managed Form decoders.
The new `laboratory_eds_form_envelopes` example consumes bytes on stdin and
emits only immutable artifact identities, aggregate counts and the matched
envelope/revision. It does not create an archive, source export or database.
No external source executable, platform or native source I/O is used.

| Upstream fixture | Bytes | Decoded UUID rows | Table / Cube / DimensionTable Forms |
| --- | ---: | ---: | --- |
| tests/Configuration803/1Cv8-16.cf | 403373 | 32 | 0 / 0 / 0 |
| tests/Configuration803/1Cv8.cf | 478122 | 99 | 1 / 1 / 0 |
| tests/data/apam.cf | 119514 | 7 | 0 / 0 / 0 |
| tests/data/apam_old.cf | 44785 | 7 | 0 / 0 / 0 |

No UUID row failed inflation and no candidate declaring owner failed the
typed decoder for any of these archives. The positive artifact
[`tests/Configuration803/1Cv8.cf`](https://github.com/saby-integration/v8unpack/blob/deba8926fab78f67b8c362c010397a38967a2820/tests/Configuration803/1Cv8.cf)
has Git blob `5868bcbc62c9c8e92da43013db4980d4f3761fa9`, SHA-256
`332add3f64fefc9d7754eb94cd9575fa08b4818844d782b94213a295293fe0e2`
and stored compatibility `80315`. Both full form descriptor records match
**only** `OwnedFormEnvelope::Direct`, with the revision-13 payload.

| Family | Declaring row SHA-256 | Form descriptor plaintext SHA-256 |
| --- | --- | --- |
| Table | `f15893950364ac507b3fc6574bf3c8e84b7e0c62dbae0c32901a4afede0d1164` | `6bee4fbb3d8d35ded7fba4a75df6aac7be03ce47a9512a8dfb68412ad1d90395` |
| Cube | `dd8d82a72aa6205d791ba8a75525be9b513e035b2b37e1bb795832fb88ca2342` | `a6cf9059eacd5c88a0af6e49506f83bac6e1ce4a6369736ea402b78562adc0f8` |

Other artifact SHA-256 digests, in the table's order excluding the positive
artifact: `250cf7c5623fba453fed6b0b3dc11bc21d17982eceecc38127a7d7ae7d5c477b`,
`4cc0f75e56d1776a94069ff0579485763902a3db0683c0826f21732f25808a1e`,
`1b45fbe048b6bcc87903e102808f5e19dffba16dfbb43fa3f2261cddc7494e80`.

No fixture bytes, generated source, Form UUIDs, raw rows or application
paths are committed. A proposed temporary download-and-cleanup operation
was blocked before any files were created; the read-only stdin census
requires no scratch directory or cleanup workaround.

## Local verification and remaining acceptance

- `cargo test --locked -p ibcmd-metadata-model --lib eds_separate_form_envelope -- --nocapture`:
  failing-first line above, then passed. The expanded library run
  `cargo test --locked -p ibcmd-metadata-model --lib` passed 118/118,
  including both profiles and the negative declaration cases.
- `cargo build --locked -p ibcmd-restructure-engine --example laboratory_eds_form_envelopes`:
  passed; all four immutable in-memory CF probes succeeded.
- `cargo test --locked -p ibcmd-rs --test integration
  nested_eds_table_cube_managed_form_source_compiles_and_reads_back_on_both_profiles
  --no-default-features -- --nocapture`: failed first during
  ConfigDumpInfo generation with "form ... has no canonical metadata reference".
  The direct-record form index had flattened EDS to the child collection;
  the complete exporter now uses the same EDS owner graph for direct and
  ordinary envelopes, retaining the full typed Table/Cube and member chain.
  The canonical source reference and owner reference are shared by Form
  and Template lookup. The corrected generated test passed 1/1 on both
  profiles: actual XML compilation, named owner lists, direct record,
  CF bootstrap, CF export including ConfigDumpInfo, both nested Form paths
  and bundle paths, and exact inflated owner/Form/bundle inverse.
  Test-created source/CF trees were removed at completion by the guard.
- `cargo xtask affected --base aa7cd7574c782d89edcafc352ed9ae396897fe1d`
  and `cargo xtask check --base aa7cd7574c782d89edcafc352ed9ae396897fe1d`:
  seven steps passed (format, workspace-crate Clippy, root compile,
  dump 1367 passed / 1 existing ignored, metadata model 118 passed,
  restructure engine 240 passed across its four suites, EDS integration
  5 passed). Physical-adapter policy passed without any baseline change;
  strict OpenSpec validation passed. The separate root MSSQL omission
  regressions passed 2 + 3 + 1.

The public archive's compatibility is historical, not an exact new
8.3.27.2214 or 8.5.1.1529 native execution. The source adapter is now
evidenced for Table and Cube descriptors; complete generated service
registry order, HelpProps role projection, initial and existing publication
on all three backends, and the DimensionTable envelope remain separate
open acceptance requirements. No service-layer refusal has been weakened.

## Initial Table/Cube publication (2026-12-04)

The new generated service-plan test first failed with exactly
`unmeasured EDS child service kind Form`. The closed owned descriptor
graph now binds the exact declared EDS Form collection, separately scoped
identity and common managed Form body/service plan. The EDS graph consumes
the bound records, preserving existing record order and virtual table and
type allocations; no physical relation is added for a Form. Default
references and the distinct DimensionTable envelope remain unadmitted by
this measured direct Table/Cube lane.

- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap
  initial_nested_eds_owned_managed_forms_are_bound_without_physical_allocation`:
  first refusal above, then passed on both profiles; checks exact parent,
  class, name and asset inventory, unchanged other registry records,
  DBNames, physical count and HelpProps/TypeIndex/NamesTables/XDTO.
  Negative missing body and wrong owner-class tests also pass; full
  bootstrap suite 214/214.
- The extended `cf_external_data_source::nested_eds_table_cube_managed_form_source_compiles_and_reads_back_on_both_profiles`
  integration test now performs a real own File create/apply/export for
  both XML import and CF load on both profiles (four database cycles)
  in addition to the CF roundtrip. It passed 1/1,
  including exact nested Form XML, body, stored descriptor inverse,
  ConfigDumpInfo presence, and byte-identical repeat. The disposable
  trees and each File database were removed and absence verified before
  moving to the next case. The candidate has empty PATH and its platform
  discovery environment removed.
- `tools/own-eds-managed-forms-sql.py` dry-run binds both SQL backends,
  both profiles, XML and CF ingress (eight cases), the public fixture pin
  and ten generated source files per profile.
- `cargo xtask affected --base 58f36bcf0a59f97a24d932c690e3ff70aa083aa3`
  and `cargo xtask check --base 58f36bcf0a59f97a24d932c690e3ff70aa083aa3`:
  all six steps passed, including 420 config-apply unit tests, its
  integration suites, full restructure engine, and the five EDS tests.
  The final expanded File XML/CF test and format/policy/strict OpenSpec
  checks were rerun separately.

This is concrete own-only initial publication; it is not independent
same-stage native service/order evidence or the retained add/edit/remove
cycle. The existing-stage EDS route still refuses a Form cohort that
does not have a complete bound service plan.

### Actual SQL first-publication matrix

Clean sealed `f03bda2064d53499ab2ba17cdb238f5e15718e88`,
SHA256 `89f49cdceaf565c3ad63c98e630e61a434968066130f70107773ee4c3bc4633a`.
Fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
All eight actual SQL cases passed (XML and CF on each backend/profile).
Each of the two Form descriptors and bodies is present in Config, the
complete Registry has the exact nested owner/class/name entries, there
is no invented default HelpProps role and no EDBT physical table.
The entire source tree matches the candidate's own CF reference export;
ConfigDumpInfo independently contains both canonical nested Form names.
Stage is empty and full SQL repeat exact. Generated ConfigDumpInfo
generation bytes are not compared between independent new databases.

| First-publication route | File 27 | File 85 | PostgreSQL 27 | PostgreSQL 85 | MSSQL 27 | MSSQL 85 |
| --- | --- | --- | --- | --- | --- | --- |
| XML | PASS | PASS | PASS | PASS | PASS | PASS |
| CF | PASS | PASS | PASS | PASS | PASS | PASS |

SQL receipt `own-eds-managed-forms-sql-797924e29a364755aa6175d228d448a1/manifest.json`,
SHA256 `3d6beae51f41d66045bf5222842f9d4facde6b76be7c45009a9652fc88ef56bc`.
All eight owned SQL databases dropped, absence verified;
11,736,034 bytes of temporary source/CF and other scratch removed.
No native or external-source connection. Thus 12/12 first-publication
combinations for the evidenced Table/Cube managed Form cohort pass;
retained membership/body/default-role changes and DimensionTable's
distinct form envelope are still separate open acceptance scopes.

## Retained Table/Cube managed Forms

The retained-membership planner regression first failed on the exact six
changed rows: the two declaring owner descriptors, their two Form
descriptors and two physical bundles were unclassified. The typed
collection projection recognizes only the declared Table/Cube Form
members, preserving every other raw field, group and owning edge. The
complete ordered Registry and affected SI cache payloads match the
independently built initial-state plans in both directions on each profile.
The unchanged DimensionTable hidden identities are retained in the
synthetic fixture; no generated identity is waived by the production proof.

The actual File regression then exposed two further failures: missing
names and placement for the removed leaf descriptors in the shared checker,
and `EDS descriptor ... needs its typed owner/registry/XDTO transition`.
The checker now binds the nested descriptor edges from the typed root
graph. The EDS service planner accepts exact Form-only collection changes
only with the source-bound Form registry projection and new owner version;
it does not rebuild EDB/XDTO for unrelated Form rows. The MSSQL routing
and optional-body omission paths use the same nested ownership census,
including the retained source-root descriptor identity and declaration.

The File test passed all four database cycles (both exact profiles, XML
and CF initial ingress), each followed by seven retained states: body edit,
descriptor edit, restoration, body omission, body restoration, whole Form
removal, and re-addition. Each state compares the complete expected source
tree except the generated CDI epoch, and requires a byte-identical no-stage
apply. All temporary state trees and database trees were dropped and their
absence checked. The SQL runner now exercises this same sequence, checking
the full SQL schema/nonservice census, exact DBNames, Form descriptor and
body census, Registry ownership, inverse SI caches and no-op repeats.
Default form roles, mixed EDS Field changes and DimensionTable Form layout
remain separate.

Local verification also passed:

- `cargo test --locked -p ibcmd-rs --lib --no-default-features retained_eds_form_omission_binds_the_root_and_declared_child`: 1/1, including both distinct owner families and stale or mismatched EDS root refusal.
- `cargo xtask affected --base ae5456bd74e98856d8765ff527074789ec62371e` selected the checker, apply, metadata, engine, schema and root EDS suites. The corresponding `check` passed all nine steps: format, workspace-crate Clippy, root compile, 131 checker, 475 config-apply, 118 metadata-model, 443 engine, 140 schema and five root integration tests (existing ignored suites unchanged). The new nested managed Form planner regression includes rejection of a mixed Table Field append.
- Physical adapter policy guard and strict OpenSpec validation passed; no baseline update.

### Actual retained SQL matrix

The clean sealed binary `bdb4a2537389546f61e0d873df4331777ddd708d`,
SHA256 `295b6aeab5a5b64c156d538f0e268a313eb56886b0accc55b684fc3100b93f35`,
passed the eight live SQL scenarios with the same public fixture pin
`0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`. The runner independently
verified each complete initial state and each of seven directed retained
states, the exact complete expected source (excluding CDI generation),
full physical table/schema census, unchanged nonservice rows and DBNames,
the exact Form descriptor/body census and nested Registry identity,
absence of unassigned-form HelpProps roles, all three inverse cache
payloads and exact no-stage repeat. Preparation changes only ConfigSave;
all successful applications consume it. Neither platform nor an external
data source connection was invoked.

| Initial ingress, then seven retained states | File 27 | File 85 | PostgreSQL 27 | PostgreSQL 85 | MSSQL 27 | MSSQL 85 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| XML | PASS | PASS | PASS | PASS | PASS | PASS |
| CF | PASS | PASS | PASS | PASS | PASS | PASS |

Thus 12/12 initial + retained cycles, 84/84 directed retained states for
the measured Table/Cube managed cohort, 56 of them live SQL. File results
are from the final local integration check; SQL results are from the sealed
commit. This does not equate to native same-stage SI evidence or acceptance
for default-role and DimensionTable Form variants.

The six complete manifests below (relative to the local laboratory)
were verified against their eight per-case receipt SHA256 values, with
all seven state scores and cleanup receipts in each case:

| SQL profile/backend/ingress | Manifest directory | SHA256 |
| --- | --- | --- |
| 27 MSSQL XML | `own-eds-managed-forms-sql-e97fcbde762041b39378dab91241d1af` | `0f7d05dbf72d876afc5b42287f83167d28b6a9ead731f8a107cd4fe54461971c` |
| 27 PG XML | `own-eds-managed-forms-sql-eb1fe431e6864e08b1188d4677e5bc23` | `c18277770b5b98449a3720d2d1b3ece68dbd98354cd115a7cdd7c7c0d8ac056b` |
| 27 MSSQL CF | `own-eds-managed-forms-sql-52a54e14e008462da494a2accc41bb96` | `1720b15d6a43f85daad5a2ff79fdd1bed1eceaafe472c45401241f54eabe93b3` |
| 27 PG CF | `own-eds-managed-forms-sql-5fdaf7b15e7b430e8f7de7ee0d817f0a` | `5e8eff6d23ef44fc1c15061fc741ec420cfdd1b69879d15fd56938140d8ea30c` |
| 85 MSSQL XML/CF | `own-eds-managed-forms-sql-889a8c9516ec46878ca165c6bd57df0e` | `310ba62a5e6eeddd3f52e3c9e4a36868a0b74276efdae730b7f746f5a7f561e6` |
| 85 PG XML/CF | `own-eds-managed-forms-sql-1c9f68ea6ab345a084b2817c752a11b9` | `d25f12f85c29168b30876bf555b1d54d6acf86e88928886ef45f2aa6d4e5201c` |

Every SQL database was dropped and its absence verified; 85,330,597
bytes of disposable SQL case files were removed. The debug build cache
(37.6 GiB) and the iter cache (4.1 GiB) were cleaned after their respective
cycles after resolving the exact owned path and checking no live consumers
or reparse points. Only the sealed executable and compact receipts/logs
are retained for the independent replay.
