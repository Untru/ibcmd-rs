# Retained ScheduledJob publication increment (#817)

This is an independently implemented retained-instance transition, not a
ScheduledJob membership create/drop implementation. The historical native
scope is `existing-scheduled-job-oracle-scope-20261203.md`: two exact profiles,
ten immutable File controls, 24 identical logical activation streams. The
read-only runtime override receipt covers File 8.3.27.2214; it does not prove
the customized native runtime case on 8.5.1.1529 or on the SQL backends.

All new source I/O for this increment uses the own `ibcmd-rs` product. No
native ibcmd, Designer or EDT CLI process is run. The historical controls and
their artifacts are not modified or regenerated.

## Typed contract

* Closed active/effective root descriptor graph, exact AST recompile, exact
  registered header of every retained ScheduledJob owner, and the exact five
  mutable metadata-default slots (Description, Key, Predefined, restart count
  and interval). MethodName, isolated Use, job membership and mixed lifecycles remain
  separate, unadmitted transitions.
* Active DBNames owner allocation, exact declared DBSchema relation definition,
  complete physical numbered job-table census, exact typed complete runtime
  row census and instance ID, owner ID and predefined state. Refuse nil or
  repeated runtime IDs, ambiguous owner/table allocations, wrong owner,
  missing/multiple designated predefined rows, unexpected activation envelope
  and stale preimages. The measured schedule shape is decoded but the original
  packed schedule and every other runtime cell are kept. Unrecognized schedule
  layouts are not guessed or rewritten.
* A false-to-true toggle adds one typed default instance with identity derived
  from the exact staged generation. A true-to-false toggle deletes only the
  uniquely designated predefined instance. Metadata-only edits make no
  runtime-table write; unrelated ordinary rows and customized retained
  instances are preserved.
* File joins only the changed runtime relation's rows to the held atomic
  private-generation mutation and verifies complete value/index postimages.
  PostgreSQL uses the held inventory and existing typed physical layout
  verifier, one INSERT/DELETE and complete before/after row multisets, and a
  separately versioned recovery artifact that reconstructs the original typed
  transition from the saved source and before rows. Exact inverse restoring
  DML and original physical preservation proofs are checked before commit.
  SQL Server binds the complete inventory and row values with exact transaction
  locks, including YearOffset, verifies shape and excludes unclassified
  relation behavior, performs one INSERT/DELETE only, and checks the full
  resulting census before commit. Runtime membership writes use the existing
  explicit SQL Server backup policy; the recovery artifact includes an
  immutable complete before/after runtime journal. The ordinary Config/cache
  artifact alone is not a claim that runtime rows can be independently undone.

## Directed evidence

RED on the pre-implementation spec checkout: `cargo test --locked -p
ibcmd-restructure-engine --test bootstrap
retained_scheduled_job_descriptor_projection_binds_existing_registry` refused
the changed descriptor as an unrelated stored row. The original historical
candidate refusal was likewise before publication; no native test is rerun.

GREEN: `cargo test --locked -p ibcmd-config-apply --lib scheduled_jobs --
--nocapture` passes the directed eight-case (two profiles × four membership
transitions) shared/runtime/MSSQL-rendered and PostgreSQL recovery replay
regression. It challenges absent/extra physical relations, wrong metadata ID,
malformed activation, unexpected predefined cardinality, stale row data,
missing backend census, and incomplete recovery preimages. These are planner
and SQL-rendering proofs, not live SQL execution receipts.

The policy inventory admits four new source paths with **zero** UUID,
name-special-case or XML-policy occurrences; all prior file records and
fingerprints are unchanged. No policy relaxation is used.

`cargo fmt --all --check`, the complete physical-adapter policy guard and
`cargo clippy --locked -p ibcmd-config-apply -p ibcmd-restructure-engine
--all-targets -- -D warnings` passed in the isolated target directory.

The isolated generated File lifecycle regression uses own CF bootstrap/load,
own apply and own export. The actual clean candidate's `build-info` reports
commit `ebc7a343988d804e6941d1e21074454169189ef7`, `dirty=false`; binary
SHA-256 `791962c67d0135bcacb48168512b06b2632bd988b5b03ec44f19e8703a6b7790`.
`cargo test --locked -p ibcmd-rs --test integration
file_infobase::retained_file_scheduled_job_runtime_lifecycle_on_both_exact_profiles
--no-default-features -- --nocapture` passed 1/1 (27.22 s), exercising **both**
8.3.27.2214 and 8.5.1.1529. Each generated disposable base retained a
customized predefined instance and an unrelated ordinary instance: three
malformed preimages refused without one changed byte, the metadata-default
edit preserved both complete rows, Predefined off removed only the designated
runtime instance, Predefined on produced a fresh descriptor-bound instance
without changing the ordinary one, repeated no-stage apply kept identical
database bytes, and own final XML export verified the new metadata.

The narrow engine suite `cargo test --locked -p ibcmd-restructure-engine
--test bootstrap scheduled_jobs::` also passed 5/5, including the exact raw
retained projection and rejection of unmeasured Use change, initial typed
seeds, multiline text and unbound handlers.

## Retained XML source overlay

RED: the directed
`file_infobase::retained_file_scheduled_job_xml_overlay_on_both_exact_profiles`
test on the runtime checkpoint with only the new regression present
(`build-info` commit `ebc7a343988d804e6941d1e21074454169189ef7`, dirty=true,
SHA-256 `fdb8129a43532ed9a50319a127348a608cd05fd1395ddb449b00e8434a0c6006`)
refused the first existing XML metadata-default stage before apply, with
`the loaded file does not export back to the edited tree` naming the synthetic
ScheduledJob descriptor. This reproduced the legacy header-only overlay loss.

The source correction routes only a selected, non-adopted ScheduledJob
descriptor through the existing exact active AST reconstruction proof in
`offline_compile.rs`, then its complete typed descriptor writer. An
unrepresented old stored field refuses the edit; no header-patch fallback
can silently lose a default. This does not designate the job registry-only,
admit new lifecycle semantics at apply, or disable the own readable-roundtrip
gate. A body-only edit does not acquire this descriptor-replacement route.

GREEN: sealed `63f646e90727e979caf3ef02eb3074c70914bad7`, `dirty=false`,
binary SHA-256 `1c41feb27484d6fffceae7a7736cf917f20696fefb85ffb52c54024fc8f316f8`:
`cargo test --locked -p ibcmd-rs --test integration
file_infobase::retained_file_scheduled_job_ --no-default-features --
--test-threads=1 --nocapture` passed 2/2 (38.10 s). The prior CF and new XML
route each ran the complete generated retained lifecycle on both exact File
profiles, including malformed runtime refusals and exact final own export.

## Real SQL Server gate witness

The reviewed own-only custody runner was extended by
`tools/own-scheduled-job-sql.py` to create one fresh disposable SQL database,
export frozen File seed copies exclusively with the sealed own binary,
customize two synthetic runtime rows and verify complete physical snapshots.
Its first 8.3.27.2214 run on the sealed `63f646e` binary passed fresh SQL
initialization, own XML import, own first apply and baseline export. All three
runtime-negative controls (wrong metadata ID, malformed activation, missing
predefined designation) refused for their distinct expected reasons and kept
the entire challenged database unchanged; the correct preimages were then
restored exactly. The *valid* retained rehearsal failed at the separate
MSSQL `ApplyCheckGate`: data reasons were not yet resolved by the bound job
proof. All disposable databases were dropped and absence verified. Immutable
matrix receipt SHA-256:
`4b315ed169cbb2316e962107c5d06c46bb358f68c7d8a4474f6f656698726aa9`.

The correction retains the bound check's typed data reasons beside the locked
runtime plan in a sealed `RegistryReasonProof`, reusable only by another
source-bound producer with its own typed eligibility predicate. The
independently re-judged SQL checker must have exactly one
matching reason per proof (owner, rule, class, kind, property path, old/new
operation); only the five schema-owned measured default paths are eligible.
Unproved reasons, unrelated owners, stale values and unmeasured Use/MethodName
are not discharged. Neither the general checker nor other gate routes become
permissive. This live RED is not a successful SQL publication receipt.

After the correction, `cargo test --locked -p ibcmd-config-apply --lib
scheduled_jobs -- --nocapture` passes 2/2, including exact live-check reason
matching and refusal of unproved owner/path/value, duplicate reason, stale
proof fingerprint, unknown reason, and the eight-case runtime matrix. A
separately eligible structural reason can use the sealed generic proof;
unknown reasons cannot be granted even by a caller predicate. Scoped
`cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings`
passed.

The sealed `a8adb72ca6ef13794003417597cfbf2a21abb905` candidate
(`dirty=false`, SHA-256
`cbe9d7c67d688a921e4ee25f036c2ea973a6e6bd8d3fe1627f2e95f1a4004d52`)
advanced the real MSSQL27 valid rehearsal past the metadata/runtime gate.
It then hit the separately known duplicated selected-guard temp relation
`#ibcmd817_snapshot_Config` (SQL Server 2714) on this isolated worktree,
which predates the integrated guard namespace correction. This failed
rehearsal preserved the entire staged database and catalog exactly. The
three malformed preimages again refused distinctly, and the owned DB was
dropped, absence verified. Matrix receipt SHA-256:
`caac2e341006e13a5156a267b42554cb6629165d46bd22cf30fc3de3f8177db4`.

## Real PostgreSQL exact recovery (both exact profiles)

The sealed `63f646e` own binary and the own-only SQL custody runner completed
all four retained XML stages (defaults, predefined off, predefined on,
inverse metadata defaults) on a freshly created, disposable PostgreSQL base.
All three directed malformed runtime preimages refused for their expected
reasons; complete challenged snapshots were unchanged. Each successful stage
was recovered through the own `postgres-config-recover` command from its
immutable recovery artifact: the complete staged source, database catalog
and runtime rows matched the exact preimage. Applying that exact stage again
reproduced the runtime identities and values. The ordinary customized row,
complete packed activation and every retained runtime cell were preserved;
only the designated predefined instance changed during toggles. The schema,
allocation book and registry remained unchanged; own applied XML and the
no-stage repeat were exact for every stage. Inverse metadata restored the
original XML while preserving the freshly seeded runtime instance. The
created databases were dropped and absence verified. Both exact profiles
8.3.27.2214 and 8.5.1.1529 independently completed the four-stage matrix,
with 2/1/2/2 runtime rows and three directed negative controls per profile.

| Own SQL matrix | Immutable manifest SHA-256 |
| --- | --- |
| PostgreSQL 8.3.27.2214 | `be1f3cae1143435c5abb11c8d4eecccd9e9e975d7f75c7760ef22ac04ab953bc` |
| PostgreSQL 8.5.1.1529 | `cda648f592fae5342c0104dd691c9b98211f29b9ed0784a6db7c11f4c9107a9e` |

These are own-runtime and own-source SQL proofs on generated fixtures,
not additional native observations on customized 8.5 SQL runtime data.

## Measured ordinary to disabled predefined pair

Read-only audit of `ordinary-to-disabled-predefined` in the immutable native
ScheduledJob matrix (`27cb23fc61f506340d81b507c3046d271edb9f008228a28fdb9aed244c8c190e`)
reveals exactly the same pair in both profile source transitions: `Use`
true→false and `Predefined` false→true together. The existing first-instance
writer binds the new disabled row to the effective descriptor. The raw AST
projection admits only this paired Use direction, and the typed checker must
find the companion Predefined reason on **the same owner UUID** with the
exact direction. Existing ordinary runtime rows, including their Use flags,
are not rewritten; only the new instance is seeded disabled.

The frozen physical before/postimage row census confirms, independently of
the XML, `_ScheduledJobs53` **0→1** on each profile; that one native instance
has `Predefined=true` and `Use=false`. There was no pre-existing ordinary row
in these two native controls; the own generated runtime-row test additionally
challenges preservation of an existing enabled ordinary instance.

| Profile | Frozen before-row census SHA-256 | Frozen applied-row census SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | `41bb69aed0830e975863ba0a7f50059d72e7ea5b4f9557b331d57a0e300e99e1` | `bb9f8059bc2c2d795a809a677b82d10fee364d32f1114060d7a450fdc59b8acc` |
| 8.5.1.1529 | `379c88ddea6dfd09e0dcf132633225b144c232cd259b402514ca1e3a63011aff` | `f194d5ccd935e1044893d3ea71b33069127aec15218ece42098573078afdd12b` |

RED on `a8adb72ca` with the new engine regression:
`retained_scheduled_job_ordinary_to_disabled_predefined_binds_measured_pair`
failed exactly with `retained ScheduledJob changes a field outside the measured
defaults`. An isolated Use true→false edit remains refused. The historical
`docs/apply/evidence/restructuring-check/validation.md` records an actual native
Use false→true metadata change in the old BSP batch, but no complete before/
after ScheduledJob runtime-row census. The old lab artifact path documented by
its script is unavailable. The immutable customized File27 runtime control
contains description/key, retry and predefined-off transitions, not isolated
Use. An isolated Use transition with existing runtime instances therefore
still needs its actual semantic evidence; the paired seed case is not a
claim about whether native would modify existing instance Use.

After the correction the narrow bootstrap suite passes 6/6, and the
config-apply ScheduledJob suite passes 2/2 (ten runtime cases across the
two exact profiles, including the disabled seed and unchanged ordinary Use;
the gate refuses a missing or different-owner companion reason). Scoped
Clippy for both crates and all targets passes. The own SQL custody runner
has a separate opt-in combined case and an explicit no-fallback initializer:
it initializes the pre-created transport database without permitting default
server data/log placement. Reviewed custody creates and inspects both MSSQL
files under the exact owned F-volume directory. This is required when the
instance's default D-volume is below the reserve.

The clean sealed `5dfef3723549f0d1cbda7c52d69c1f40a5907917`
candidate (binary SHA-256
`70c8219e0ad992806d6fca4245e77937747ee6d5bc9b4f925220b8be2c933491`)
passed both own File regressions in 106.11 seconds (CF and XML, each on
8.3.27.2214 and 8.5.1.1529). Each route executed the original enabled
predefined seed lifecycle and the new measured disabled paired seed;
the enabled ordinary instance remained byte-identical throughout. Three
malformed runtime preimages and the then-unadmitted isolated Use edit were
refused with an unchanged complete staged 1CD. Own export reported the
effective disabled definition and no-stage repeat was byte-identical.

## Complete retained version-2 descriptor (header, method and Use)

RED on `5dfef372` (tests-only follow-up): the two retained engine controls
failed at the previous `outside the measured defaults` guard on a
standalone Use toggle and MethodName change. The typed descriptor proof now
admits every field of the closed version-2 payload after verifying both
complete AST roundtrips in their respective closed graphs, including the
same owner UUID and a declared CommonModule/valid handler. The header is not
an opaque exception: the source path/name and registry header transition
are independently verified by the root registry projector. Invalid method
and name controls still refuse. The runtime relation is keyed by `_MetadataID`,
not the mutable job name or handler; its rows have independent instance
Use/default fields. The complete cohort therefore preserves every existing
row across standalone Use, rename and method changes. A new predefined seed
uses the effective Use, and a designated removal remains exactly one row.
The admission covers both boolean directions (including an exactly empty
ordinary cohort) with no artificial paired-property dependency. Unknown
boolean lexemes and unproved owner/path/old-new gate reasons still refuse;
presentation-only changes use the same held runtime proof without inventing
a blocking reason.

The narrow bootstrap tests pass 6/6; the config-apply tests pass 2/2 with
eleven cases per profile, now including standalone Use in each direction,
ordinary-only Use with populated and empty cohorts, handler, rename and
Synonym. In each case the full bound row preimage, exact SQL guards, shared
plan and recovery roundtrip are checked. These are own-runtime controls,
not new native observations of populated standalone Use or rename.
The separate optional `Ext/Schedule.xml` body (`.0`) and physical definition
membership still require their own source/runtime/schema transitions.

Clean sealed `aa1ae5d1d782a1a17787b923e28e8ac31174cfa0` (SHA-256
`f8c8ea28da9d9b7bcebbbef8e861f15966bbb2be6f6f42e1243bc49f05a7542a`)
passed the two actual File CF/XML regression tests in 94.09 s. Each exact
profile used nine own source stages, preserving the complete ordinary and
predefined row values over standalone Use in both directions, the paired
disabled seed, and the stable-UUID rename+MethodName change. Own export moved
to the renamed path and read the exact new method and Use; no-stage repeat
was physically unchanged. The three malformed runtime preimage refusals
remain byte-identical.

## Real integrated SQL Server 27 standard retained lifecycle

The integrated clean `3b7667df94b45f2d60316e2dfd77c1e6f51772b4`
candidate (SHA-256
`fecf2473cbf79e2eaa400576112a9bda95357101a3da3617bbbb814e22abecaa`)
includes the distinct selected guard namespace and exact runtime gate fixes.
The standard retained defaults/off/on/inverse matrix completed successfully
in actual SQL Server on profile 8.3.27.2214. All three directed negative
preimages refused without changing the full challenged catalog or rows.
All four transactional rehearsals rolled back to the exact staged preimage.
Off/on membership operations produced durable own backup artifacts, checked
by `RESTORE VERIFYONLY`; each restore returned the complete staged source,
schema, catalog and runtime rows, then reapplication reproduced the exact
runtime values and generated identity. Every applied source export and
no-stage repeat was exact; runtime row counts were 2/1/2/2 with the customized
ordinary instance retained throughout. The owned transport database used
explicit F MDF/LDF files and no default-volume fallback; the unique
database was dropped and verified absent. No native source I/O occurred.

Immutable matrix manifest SHA-256
`13084fa9da09a8a63059511680274db39af946c7da703cab5e5c63f4601b6264`,
case receipt SHA-256
`ebf9f409141eb0ec53fc97af2a6d7e00037520fde80c337666991ad7b8e1a6f7`,
runner SHA-256
`b2cb8807d0d4c3e31f48bfdfed00fb36ba9964b999a0b348eaf65eede9109528`.
This candidate excludes the subsequent standalone Use/rename/method and
paired Use extension; their SQL live controls remain separate, as does
actual SQL Server 8.5.1.1529 on the exact profile capability.

## Physical ScheduledJob definition membership planner

The first-add/remove engine regression was RED on `0aa287561`: the
registry projection refused because ScheduledJob membership required its
separate structural transition. The added checker regression was also RED:
it had an exact `ObjectWithStorageAddedOrDropped` reason for the Job owner
and the Configuration `ChildObjects/ScheduledJob` transition, outside the
retained-only admission. The corrected projector binds all active jobs
(including owners to be removed), every selected added/removed/retained
definition, the exact checker object/reason inventory, and the old registry.
No other metadata, extension, registration or physical namespace change is
inferred from these reasons.

The shared table plan binds every allocated job UUID and number and the
complete active DBSchema and held backend relation census. A genuinely new
owner allocates the next DBNames number (and the first physical traversal's
Constants singleton reservation when absent). Removal drops only the
relation belonging to the removed definition, after validating every row's
metadata UUID and full instance identity/type; unrelated job relations and
rows are retained. The old DBNames allocation remains retired, as with the
existing monotonic allocation ledger. Reintroducing the same UUID uses its
own old allocation; it never consumes another retired owner's number. New
predefined definitions seed from the effective typed descriptor; new ordinary
definitions start empty. The exact Config/Params/DBSchema/SchemaStorage
projection and the runtime/schema changes are published in one generation.

File consumes the table Define/Drop and row edits in the private generation.
PostgreSQL takes its protected DDL catalog lockset and requires exact
recreation proofs of a removed relation; its distinct membership recovery
artifact rederives both the original and effective definition inventories
and exact DBNames/schema from the stage, validates every saved row, and
recreates the removed relation or removes the newly introduced one. SQL
Server locks the full held source, verifies the existing relation behavior
and exact rows, rejects unrepresented dependent objects/DDL triggers, and
uses transactional DDL and an immutable runtime journal. Existing mandatory
backup handling covers these destructive membership changes. All three
executors verify their complete postimages.

Narrow bootstrap 7/7, config-apply ScheduledJob tests 3/3, and Clippy all
targets on both affected crates passed on the exact production diff. The
new matrix covers six ordinary/predefined add/drop/reintroduction cases per
exact profile, populated removed-owner rows, missing/extra/occupied physical
relation refusals, exact shared plan, SQL transaction DDL, and PostgreSQL
artifact replan. This does not yet claim actual native or live SQL physical
membership parity; the separate own File and real-backend controls are
required before a broader acceptance statement.

The first sealed File control on `48d67558` completed the first definition
addition, but its reader test used an assumed uppercase physical name.
`c3c3aec3` corrected the test to bind the exact spelling from the complete
case-insensitive table inventory; it confirmed successful first allocation.
The next real addition, retaining the first job and adding another ordinary
job, then exposed a distinct typed checker reason on
`ChildObjects/ScheduledJob[CovTemplate]`: the previous planner accepted
only unlabelled singleton membership reasons and refused the stage through
S1. That RED is not counted as acceptance. The fix binds this optional
label to the exact verified added/removed job name (and binds old/new names
for one-to-one replacement); an arbitrary nonempty label cannot be accepted.
The new directed two-job checker controls on both profiles accept genuine
named additions/removals and refuse a substituted unmatched label. Config
apply ScheduledJob tests pass 4/4 including that control and the prior
physical/runtime/atomicity matrix.

The clean `9f169304409a1a534cf961af68f5eab865924144` candidate
(SHA-256 `c518855a2ff575372476e07e73681eb36bc60ccd6a414202afe22433709a2058`)
completed the actual File definition-membership matrix in 47.26 seconds:
six own source stages per exact profile and CF/XML route (24 in total).
The previously job-free configuration allocated its first predefined
relation, adding an ordinary second definition allocated the next number
and left it empty, and the existing populated first relation was unchanged.
Removal of the first definition dropped its entire owned populated relation
while preserving a customized ordinary row in the remaining relation. A
wrong metadata owner in that retained row refused with the full staged 1CD
byte-identical. Reintroduction reused the original definition allocation
and created exactly one fresh predefined instance; the retired ordinary
definition was then removed without changing that instance. DBNames and
both old allocations persisted after removal/reintroduction; own final
source export had the exact expected definition inventory, and no-stage
repeat was byte-identical. No native executable was invoked. Live SQL
definition membership and native parity remain separate evidence.

## Retained and seeded Schedule body

The body-specific engine regression on `451514179` refused with
`registry-only owner has an unmeasured auxiliary asset`. The existing
Schedule XML packer also silently accepted an unknown attribute/child,
duplicate selection and invalid time. These directed RED cases are not
acceptance. The corrected body route binds the schema-owned `.0` asset
to its exact job identity and source graph. It decodes one complete
compressed compact schedule, verifies date/time and counted weekday,
month and detail structures, and refuses unknown XML children/attributes,
invalid calendar selections and incomplete payloads. The existing runtime
activation condition is independently validated and preserved, including
custom nondefault schedules. Initial/predefined-on seed uses the effective
typed source schedule if present, otherwise the measured default. No new
native observations are attributed to these rules.

Own isolated `f32b094ad620a0d4dc56724396f014a884ad8db9` (clean build-info;
SHA-256 `2811898d181e54961e554c65a0fc8b41e659d10f86f221899adb4c8ad6ffaefe`)
passed the actual File `scheduled_job_schedule_file_lifecycle_on_both_exact_profiles_and_sources`
test in 44.54 s: 28 stages (both exact profiles and CF/XML routes),
body-bearing initial predefined seed, manually customized independent
runtime schedules (predefined and ordinary), retained body replacement,
malformed activation refusal with byte-identical staged 1CD, body removal,
body reintroduction, predefined off/on re-seed from the effective body,
exact own source export, and byte-identical unstaged repeat. Unknown XML
attributes refuse before publication. Bootstrap ScheduledJob tests 8/8,
config-apply ScheduledJob tests 5/5, strict Schedule packer 1/1, scoped
all-target Clippy and the physical-adapter policy guard pass. The shared
SQL plans and recovery paths have typed body controls; actual live SQL
body publication and native schedule-body parity have not been measured.

## Actual MSSQL 8.5.1.1529 retained runtime

Exact integrated sealed `6a180047465f4ef2cfa6854b5aa75520618dbb99`, SHA-256
`4165102e4e99f3c9712f6f9a73bda5c8d6d0403865ceedd8a9e72afbc39a322a`, completed
the same four-stage own MSSQL retained runtime matrix (defaults, predefined
off, on, inverse defaults). Three malformed runtime preimage controls
refused with full database preimages unchanged. All four transactional
rehearsals rolled back exactly; both off/on produced verified backups,
restored the exact staged preimage and deterministically reapplied. The
user-customized ordinary row, unrelated schema and application data,
DBNames and registry stayed intact; own source export and unstaged repeat
were exact. The unique disposable F-owned database was dropped and its
absence verified. No native source executable ran. The immutable manifest
`own-scheduled-job-sql-b4a4ad9973f34f9f9deae0a109fad377/manifest.json`
has SHA-256 `7013981c7feb962628902dfe3236b27341ef8621bcb038a08262302b8f4fac51`.

## Real SQL definition-membership preimage corrections

The first real MSSQL85 definition-membership control on sealed `6a180`
completed prior-job-free first allocation, exact backup restore and reapply.
Its initial harness classified the two schema service relations as unrelated
application tables, which was a comparator error, not a candidate refusal.
The next trial independently parsed DBSchema and SchemaStorage and verified
the same first addition, ordinary second addition, both backup/reapply
roundtrips, source exports and unstaged repeats. Populated owner removal
then refused unchanged with `retained ScheduledJob runtime SQL requires the
complete ordinary exclusive publication scope`. The final batch had a stale
retained-only restriction against any removed Config rows. The exact
definition/body render regression reproduced this refusal before the fix.
`40e39b1dee0dc6b746f6ff9aadb22cf379e83df3` binds the removal set independently
to the typed dropped owner descriptor and any retiring `.0` Schedule asset.
It permits only that complete set, refuses missing, substituted or duplicate
names, and still forbids mixed structural phases and dynamic deletion rows.
The two failed/partial trials were both dropped with absence verified;
the second immutable manifest is
`own-scheduled-job-sql-46022b3935b94134b9c15261b715fc70/manifest.json`
SHA-256 `a4b91dc7c69524ca96122668b80346ae7bcbe352e021e5bdda4db184c9123fda`.

On the same unchanged `6a180` candidate, actual PostgreSQL27 first and
second additions, exact `postgres-config-recover` of both, deterministic
reapply, export/repeat and a wrong retained ordinary instance metadata
UUID refusal all passed. Populated removal then refused unchanged with
`empty PostgreSQL restoration lacks complete original catalog proof`.
The old generic structural recreation guard required *all* dropped tables
to be empty, although the separate job journal already held validated old
instances. The fix `0ab11937ca0628fc639a25b2fa9cb69d8525d6f5` keeps ordinary
structural restore empty-only; only a verified dropped-job transition can
bind a nonempty restore count, derived from its exact typed old rows and
checked against the original physical state and complete catalog proof.
Before destructive DROP, a separate catalog-locked generated relation
witness proves all original persistent shape is reproducible by the actual
typed renderer, refusing unrepresented properties. Recovery recreates and
compares exact saved rows, row digest and catalog, normalizing only proven
regenerated own index identities. The targeted populated-job restoration
proof test (exact, missing, duplicate and mismatched counts/proofs), all
five ScheduledJob config tests, scoped all-target Clippy and policy pass.
The partial PostgreSQL run's disposable database was dropped and absence
verified. Immutable manifest
`own-scheduled-job-sql-262e5342504d4472960e040c401d2e3f/manifest.json`
SHA-256 `d9eac4b3c280115a28536493eb128d9f247aabc0990d62740484c8e3d95017e0`.
Neither partial trial counts as complete SQL membership acceptance; the
corrected sealed integrated real-backend reruns are still required.

### Corrected real MSSQL85 definition membership

The independently integrated candidate `177e2bd9a09d6338c1f3135715ed5bd9b1ce54f9`
from `6a180` includes both SQL scope corrections and the Schedule body
implementation (fixture revision `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`,
clean build-info, SHA-256
`bb966d07ddc947cec0c42d325f7fe822727ef6d25f5942c8840657e9478d3a27`). It
completed all six actual MSSQL85 definition-membership stages: first
predefined add to a job-free configuration, ordinary second definition,
populated predefined owner drop with an unrelated ordinary row, original
definition reintroduction, populated ordinary owner drop, and final drop
returning the source to its original job-free state. The wrong metadata
UUID in the retained ordinary row refused with the full exact staged
preimage unchanged. Each stage had a successful exact transactional
rollback rehearsal, verified recovery backup, exact staged backup restore,
deterministic reapply, own XML export and exact unstaged repeat. Ledger
checks retained retired numbers and reused only the original definition
allocation. The entire unaffected physical catalog, typed published schema,
SchemaStorage and unrelated application data remained exact. Additional
offline verification of all six saved original-apply and reapply postimages
confirmed identical catalog/schema/registry/DBNames generations and runtime
rows; the two new predefined instances used the exact source defaults and
distinct instance identities. Unique F-owned database dropped and absence
verified. No native source executable ran. Manifest
`own-scheduled-job-sql-319578bb1e5943c4948837ae122ba7cf/manifest.json`
SHA-256 `a1b66d4fa4f8d4ba291a9f34640f40505f913fdec7d9aa60dc2277fae95f7d94`.

### Corrected real PostgreSQL27 definition membership

The same exact sealed `177e2bd9` candidate completed all six actual
PostgreSQL 8.3.27.2214 definition-membership stages, including removing both
populated owners and reintroducing the original definition and final
job-free inverse. Each stage independently recovered the complete staged
preimage with `postgres-config-recover`, reapplied deterministically, and
verified identical applied versus replayed physical catalog, DBSchema,
SchemaStorage, DBNames generation, registry and job runtime rows. The
ordinary runtime row remained exact across removal of the other owner;
both predefined seeds used exact defaults and fresh identities. Two directed
negative preimages (wrong metadata UUID in a retained ordinary row and an
unrepresented persistent table comment on the removed owner) refused with
the full staged data/catalog unchanged; the custom comment was separately
read back unchanged before restoring the generated pristine catalog. Own
source exports and unstaged repeats were exact. The unique disposed database
was dropped, and its absence in the exact F-owned cluster verified.
No native source executable ran. Immutable manifest
`own-scheduled-job-sql-068a2f1730a94fb6ba5c4d73ea1a7d69/manifest.json`
SHA-256 `dd744468150dec778be214e512bba4450a3d46dd38e02d57f480d9ae64176a53`.

### Corrected real PostgreSQL85 definition membership

The first `177e2bd9` PostgreSQL85 trial passed both additions, both directed
negative preimages and populated drop, recovery and deterministic reapply.
Its unstaged repeat then failed closed on transient `55P03` lock contention
on `public.params`; full database preimage remained exact and the disposable
database was dropped with absence verified. That partial manifest is
`own-scheduled-job-sql-52e6d72461944b7d80b7784a27ccbe60/manifest.json`
SHA-256 `9d00640a74ac9b07c7b7451c8073743ab6969d343e434ffc9b87e8cae0372441`.
No server configuration or process/session changes were made. The harness
now permits only a bounded retry of an unstaged repeat with exactly that
diagnostic and proven unchanged full preimage; the full subsequent trial
actually needed no retry. It completed all six actual PostgreSQL 8.5.1.1529
stages, the same exact six recovery/reapply/export/repeat cycles and both
wrong retained metadata and unrepresented dropped table comment negatives.
Original definition allocation persisted on removal/reintroduction and the
new predefined instance identity was distinct, with exact effective source
defaults; the unrelated application data and catalog were exact. Final
source returned to job-free. Unique F-owned database dropped and absence
verified. No native executable ran. Immutable complete manifest
`own-scheduled-job-sql-f5f6f994760449e0a37b60e2c291770f/manifest.json`
SHA-256 `e645c4621172e9d4816d208da274bb4e6d11aaaa27e0e9fc74517f68fbb2bdeb`.

### Corrected real MSSQL27 definition membership

The same exact `177e2bd9` candidate completed all six actual SQL Server
8.3.27.2214 definition-membership stages under the same strengthened
harness: wrong retained owner negative and unchanged exact preimage,
transaction rollback rehearsals 6/6, verified recovery backups and exact
staged restore/reapply 6/6. Each original-apply/reapplied runtime row,
physical catalog, typed published schema, SchemaStorage, DBNames
generation and registry matched; unrelated ordinary runtime rows and
unrelated application data remained exact. Both predefined seeds used
exact effective descriptor defaults and distinct instance identities.
Reintroduction reused the original monotonic definition allocation; final
drop returned the source to the original job-free form with retired
allocations retained. Exports and unstaged repeats 6/6 exact. Unique
F-owned database dropped and absence verified, no native executable ran.
Immutable complete manifest
`own-scheduled-job-sql-20badd4b28d745baa78de27433aa9f29/manifest.json`
SHA-256 `3fe7243b3aa5237fe83faa1a14fd649ecfb56e5384d0681412bc3d2bc45f0ff1`.

Thus actual own SQL definition-membership coverage is complete for the four
exact profile/backend combinations on this independently integrated seal,
24 lifecycle stages with complete recovery and source inverse. This is
own behavior evidence, not a new native definition-membership measurement.

## Actual Schedule body dispatch RED and correction

The first real MSSQL27 body trial on `177e2bd9` verified the initial
body-bearing job bootstrap, exact effective activation seed against the
stored `.0`, and own source export. The directed malformed runtime test
then exposed an actual admission gap: a body-only replacement of a
retained ScheduledJob with corrupted ActivationCondition succeeded against
the isolated test database (exit 0). The SQL top-level registry candidate
recognized Role/Form retained body owners but did not route the known
ScheduledJob `.0` owner; the general copy checker could therefore bypass
the otherwise complete body/runtime binder. This is RED, not a valid
body lifecycle proof. The disposable database was dropped and its absence
verified; no user database was involved. Immutable partial manifest
`own-scheduled-job-sql-1aa72212ef2246ef9375c53976f40ebe/manifest.json`
SHA-256 `36876562284cf8ec45dddac7119bc646f12ec12845de820f2c9b656dccb31c31`.

A directed full SQL routing test reproduced `Schedule -> ScheduleChanged`
being unselected before the fix. `8b64342e62729e5317f768eadec3c0a4e3348af0`
adds a separate *required* ScheduledJob route hint: the exact active root
owner and changed/new schema-owned `.0` or typed removal marker, not a
generic `.0` name. The SQL dispatcher now refuses this route unless its
ordinary profile/history preconditions and complete bound runtime proof
hold, even when ordinary optional registry dispatch is otherwise disabled.
The portable body selection independently uses the physical source delta,
not a checker stats prefilter. Synthetic add/replace/remove/seed controls
on both profiles now select the required SQL scope and refuse a missing
held runtime witness; ScheduledJob config tests 5/5, scoped Clippy and
policy pass. Corrected live body reruns remain necessary.

The common sealed `baf5456f424b794d3b8efadbfc28864b6447a1a2`
(SHA-256 `76c46c8c8c02a56c3a4a8972bedc8b3a8016c9c1a99982f01d78a1252eec0b62`)
corrected that exact real MSSQL27 negative: malformed ActivationCondition
now refuses with the entire corrupted staged preimage unchanged. After
restoring the original value, initial body seed and the actual retained
replacement passed full transactional rollback rehearsal, verified backup,
exact staged restore, deterministic reapply (stored Schedule and row
inventory exact), own XML export and repeat. The next body removal exposed
a distinct existing SQL XML staging omission. Its strict verifier refused
before writing ConfigSave because `Schedule.xml` was absent from the new
tree but the old `.0` would remain. This is partial evidence only;
disposable DB dropped and absence verified. Immutable manifest
`own-scheduled-job-sql-7254240dfb6a43d0a5cbadc02b1b5b95/manifest.json`
SHA-256 `bea41ddf138eee0786e2446214e02b0fa42675c1be6e494f68db0456a3ff501e`.

The narrow SQL overlay regression reproduced an empty target-descriptor
capture census for a retained ScheduledJob with an omitted Schedule.
`ee729c01c39015427d3216ff69b09fa67cd4019f` adds a separate omission witness
to the whole-source SQL patch overlay: source-manifest absence of the
exact schema-owned asset, prior exported descriptor and pinned source
descriptor same kind, UUID and name, exact unique body/owner `versions`
entries and no overlap with whole-owner/other body removal or staging.
It emits only the `.0` removal, not definition removal. Missing or stale
prior owner, wrong kind/name/UUID, stale source hash, unsupported suffix,
missing/duplicate versions and an explicitly present Schedule refuse the
omission witness. Existing partial-import and other omitted-body rules are
untouched. Both SQL transports use this full-source overlay. Narrow delta
tests 3/3 including the former RED and prior Form/module controls; actual
export TreeComparer Schedule identity test 1/1; override-stage 12/12;
policy pass. A new full live body removal/re-addition/inverse must still
be measured on the corrected sealed candidate.

## Completed own SQL schedule-body matrix (2026-12-04)

The corrected clean `0c8b470d5625b362b4c8a9dba25940da4d14edfd`
candidate, SHA256 `edf34855a1e85dd7c1821dbb48504d80817ca5d3133b0bf3772b4273580f877a`,
passed `tools/own-scheduled-job-sql.py --schedule-body` on both backends
and both exact platform profiles. Every case binds the owned target,
initial body and populated runtime rows; five actual transitions
(replace, remove, re-add, off, on) each have exact source readback and
repeat. The malformed ActivationCondition negative preserved the entire
preimage on every route. The MSSQL rehearsal/backup/restore and PostgreSQL
transactional recovery/reapply checks all passed. No native invocation.

| Backend/profile | Receipt directory under the lab | SHA256 of manifest.json |
| --- | --- | --- |
| MSSQL 8.3.27.2214 | `own-scheduled-job-sql-ecbc880865834cb1b82f5928b646aba9` | `404bd9d70a2bdab3c1a6de4e33f8421761a3506c4ae77b144493eb44dffb8bab` |
| PostgreSQL 8.3.27.2214 | `own-scheduled-job-sql-1c2679aea5014c0ba9a6a10c4c899897` | `b83c455086ed9f2f614f555cce27fca8b20ec7b87e65b905c59b4a489d23db0f` |
| MSSQL 8.5.1.1529 | `own-scheduled-job-sql-5e0075ecee9c44859a25afe260d37376` | `f7334fb60abfe231b532c6b172f58636b03ee03e6b3c9af296f4149c57ef8089` |
| PostgreSQL 8.5.1.1529 | `own-scheduled-job-sql-bc62c38f8fb44660805892bc59c9410c` | `fb79cb9fba6140dec8a80343d6c234a3080aad601b05591bbcf8044d404f164f` |

All four disposable databases were dropped, absence verified, and
88,191,886 bytes of disposable scratch removed immediately; compact receipts
remain. This proves the measured own-only body lifecycle and does not claim
new independent platform same-stage parity or arbitrary mixed stages.

## Integrated regression replay (2026-12-05)

After integration of the subsequent shared SQL source-deletion changes and
master `ee3ebbf70`, the clean sealed candidate
`b958f5af57670f8aa6c01e89a2a8640b858504c5` (SHA-256
`f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`)
again passed the four actual SQL `--schedule-body` cases. There were 20/20
successful lifecycle stages, including byte-exact source, actual runtime
rows, schema/DBNames, rehearsal, recovery and repeat; every malformed
ActivationCondition control refused without changing the staged preimage.
The immutable completed manifests were independently read back with
`complete=true`, one case per manifest and `native_invocations=0`:

| Backend/profile | Receipt directory under the lab | SHA-256 of manifest.json |
| --- | --- | --- |
| MSSQL 8.3.27.2214 | `own-scheduled-job-sql-0e10b9080ded4f88a1ba6c5289b5af4f` | `827a669521b773652504632d5bcf9143be8d9d242423ef7a5c5ab74167119f88` |
| MSSQL 8.5.1.1529 | `own-scheduled-job-sql-6c0d37604d5849e6855e112d353f1a8a` | `c2563d96afc29e6391f8fda68461d01da1f93de818bd2676e3219133131217d1` |
| PostgreSQL 8.3.27.2214 | `own-scheduled-job-sql-63136973342c4adc9599911afe9f5bef` | `e990b0b07e83f798a32ece29f19f17b135ca43ea521799e9686ffe4499ac1b79` |
| PostgreSQL 8.5.1.1529 | `own-scheduled-job-sql-09f37ba0fe664bf3b5b1ee451aef9d00` | `220bdfee05d6f6954ee53ca3979f799e4136109fd07d6f9d2b8fc04f7065c582` |

The first MSSQL85 attempt stopped on Windows manifest atomic-renaming access
failure, after four complete stages. Its disposable DB and scratch were
removed and verified absent before the fresh successful invocation. All
five exact owned targets (including that interrupted attempt) were dropped;
109,658,065 bytes of disposable scratch were removed. Compact evidence only
was retained. These are regression measurements of the same supported
scope, not completion of all ScheduledJob/native command variants.
