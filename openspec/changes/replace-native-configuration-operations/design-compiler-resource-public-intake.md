# Compiler resource policy B: public intake and publication

Status: scoped implementation proposal. Component A and its reviewed correction
are immutable dependencies. No production change or completed acceptance is
claimed by this document.

## Contract and smallest public slices

Reuse SourceOperationPolicy and the existing complete codecs. Library defaults,
explicit ResourceLimits/ReaderLimits and serde remain bounded compatibility
contracts. Normal source operations select Source explicitly at their adapter;
payload data, native profiles and failed quota checks never select that policy.
There is no retry through a different compiler when resources or cancellation
fail. Existing semantic module-versus-whole-tree selection stays unchanged.

The work is split into complete public slices so an owner-only foundation is not
presented as a working unrestricted command:

1. **B1: shared public CF configuration load, File and SQL.** Remove implicit
   payload ratio/aggregate/count ceilings from the actual common CF-to-stage
   route, retaining complete stream and container validation. The common
   cf_stage_rows/cf_load_rows route is used by File plan_cf_stage and SQL load.
   Prove a valid small, strongly compressible module through those public routes
   before any broader XML/compiler selection claim.
2. **B2: public XML import and CF bootstrap/load.** Propagate Source through XML
   inventory, already-reviewed A compilation, CF assembly/overlay, readback and
   atomic publication. This includes normal base-free, existing-base and SQL
   extension module/tree compiler adapters. Prove a valid source module beyond
   the old 32 MiB reader limit with exact complete content. B1 alone leaves this
   XML/public-compiler frontier open.

Each slice needs scoped owner approval, actual public-route RED/GREEN and fresh
review before integration. No >512 MiB repeat, native process, database write or
broad build is authorized merely by this proposal.

## B1 proposed source and API ownership

* `crates/ibcmd-core/src/limits.rs`: additive explicit-policy ResourceBudget
  accounting. Bounded retains all present checks. Source retains checked actual
  counters without ratio, aggregate-factor, entry-count or depth quotas. Do not
  manufacture ResourceLimits with larger constants or silently reinterpret a
  caller's bounded budget. SourceOperationPolicy is neither serialized nor
  inferred. Existing physical-address/file-extent checks remain independent.
* `crates/ibcmd-v8/src/reader.rs`: additive explicit-policy/checked index and
  entry-read APIs over the same Format15/16 parser. Existing open/read APIs keep
  bounded behavior. Source replaces quota-derived page counts with the actual
  file/header representation bound; overlap, free-page claims, cycles, markers,
  extents, addresses and TOC divisibility remain mandatory. Source output and
  vector buffers use checked reservations and cancellation. Per-chain membership
  can use a checked HashSet because it is never enumerated for diagnostics.
  The canonical ClaimIndex BTreeMap remains an explicit allocation frontier;
  do not replace it by a quadratic ordered vector or invent a new tree in B1.
  Efficient fallible interval indexing is a separate owner task. No new parser.
* `crates/ibcmd-cf/src/payload.rs`: additive Source decoder/verification API over
  the same low-level DEFLATE loop. Preserve StreamEnd, complete input consumption,
  zero-progress/truncation, UTF-8 where required by the caller, and atomic
  accounting. Source uses checked allocation/counters/callbacks, without a fixed
  expansion ratio. Where callers only need verification, reuse a visitor of the
  same loop rather than retaining decoded bytes or constructing StorageImage.
* `crates/ibcmd-cf/src/archive.rs`: checked Source packed-archive entrypoint using
  that reader and the same header/name decoding. Default decode APIs are bounded.
* `src/mssql/cf_load_stage.rs`: normal cf_stage_rows/cf_load_rows explicitly select
  Source container and full-stream validation; retain required service rows,
  archived-deleted handling, physical filename rules and exact packed bytes.
  Bridge the existing cancellation callback. No changes to stage activation.
* `src/file_infobase.rs` and `src/mssql.rs`/its existing load dispatcher are read
  for complete caller coverage. Edit only if a second bounded reconstruction is
  actually reached by this shared CF-load path; report that exact seam first.

Public natural bounds remain owned by the backend/codec: SQL FileName128 UTF-16,
ExtName255, File field/index widths, CF15/16 addresses and host usize/u64 checked
representation. No native/profile guard is relaxed.

## B2 traced paths, requiring its next exact scope checkpoint

* XML `source_tree/{mod,reader,writer}.rs`: SourcePath/SourceEntry/SourceTree owned
  and validation variants, safe filesystem intake and atomic verified output.
  The present reader limits are 65536 files/directories, 32 MiB per file and
  1 GiB total; model constructors add 524288 files/directories, 256 MiB per entry
  and 32 GiB. Path depth64/component255 UTF-8/path4096 are implementation policy,
  not proof of universal host or native representation. Source preserves safe
  relative paths, control/reserved names, strict/ordinary operational-directory
  rules, non-UTF8 refusal, case-fold conflicts and UUID provenance scopes. Actual
  host path errors remain real errors. No symlink/reparse relaxation.
* CF `{bootstrap,overlay,archive,payload,writer,tree}.rs`: complete Source
  materialization, owned StoragePayloads/StorageImage, unchanged native layout,
  existing atomic publication plus full reopen/stream comparison. Writer and
  reader selection must agree; removing only the first decoder quota is not
  sufficient. Retain explicit bounded wrappers.
* Root `src/{load.rs,load/compiled.rs,commands/cf.rs,extension/build.rs,
  mssql/base_free_cf.rs,mssql_extension_load.rs,mssql_extension_tree_load.rs}`:
  explicit forwarding into A and Source CF publication, including sanitization,
  filtering and reconstruction of SourceEntry/SourceTree. Keep source/base
  identities, native profile selection, exact namespaces and transactions.
* `src/mssql/{empty_stage,offline_compile}.rs` and File `plan_stage`/
  `load_onto_target` need caller coverage: base-free staging uses the existing
  stage compiler, not A's limited legacy bootstrap. Its successful output must
  not be rebuilt through bounded patch/outcome constructors. Do not fabricate
  a SqlClient, base or metadata graph to make this route run.
* Newly found public authored external intake
  `crates/ibcmd-compiler/src/compiler/external_intake.rs` calls strict bounded
  source intake. It needs a separately reviewed Source forwarding seam for the
  same grammar; no EPF/ERF/package capability expansion.
* Newly found `src/conversion.rs` invokes bounded source-tree readers for EDT
  conversion. This is a separate public frontier until explicitly scoped; it is
  not silently made unlimited by a CF-load change.

## Permanent RED/GREEN and refusal design

* Construct a clean-room valid tiny configuration and module with existing
  writer/packer APIs. A highly compressible complete module body exceeds the
  current 200:1 ratio with a small decoded buffer. The actual public CF-load
  refusal must be that ratio, not missing service rows, a malformed frame,
  unknown profile or a fake database. Preserve the RED command and exact code.
* Use a generated comments-only valid UTF-8 BSL module of 32 MiB+1 for the actual
  public XML/CF bootstrap/import route. First verify its small control. The
  RED must identify the current reader's per-file quota. Do not bypass intake
  with an invented canonical graph. Generate the large bytes at runtime and
  keep no large assets in Git.
* Validate every stored module byte/digest after public loading and independent
  own readback; preserve row order, untouched rows, stage/previous backup and
  source identities. Candidate PATH excludes platform tools.
* Prove File and SQL through disposable owned targets. No mock SqlClient or
  substituted baseline. Coordinate exact SQL target/connection and allocation
  before actual database execution. A shared-function test alone is not a SQL
  publication claim.
* Small explicit bounded controls still reject their declared quotas. Source
  loops cross those accounting boundaries without giant allocations. This does
  not stand in for an unrun million-entry public corpus.
* Reject trailing/truncated DEFLATE, invalid header/marker/address/overlap/cycle,
  duplicate names/destinations, missing references, source collisions and stale
  bindings. Cancellation and checked allocation/overflow remain typed and must
  not publish output, stage or replace a previous backup. No resource failure
  falls back to another compiler or native tool.

## Explicit remaining frontiers and non-claims

Adjacent semantic XML/model, DCS/form/template/asset/body encoder quotas and the
legacy ModuleContainer importer remain separate until their exact normal callers
are reviewed. Existing SourceEntry Arc metadata and canonical-model/intake
allocations also require honest accounting; this work does not promise that
every existing small metadata allocation is fallible merely because payload
quotas are removed. Compression/profile identifiers and the unclassified
16-byte storage suffix rule are unchanged. No source-verification override,
vendor adaptation, generated schema JSON, dependency, native fallback, new
resource cap or speculative replacement solver is part of B.

## B2.1: ordinary standalone configuration bootstrap

The first concrete public B2 scope is the existing ordinary configuration
`cf bootstrap <source-dir> <output.cf>` branch, not the separate `--base-free`
stage compiler, external package, extension, database or overlay path. The
existing compiler already admits clean-room Configuration/CommonModule XML
and a module body. Keep that exact admission/profile/language selection and
storage inventory, not a newly constructed substitute graph or fallback to
the base-free compiler.

* Add explicit policy/checked ordinary source-tree intake, safe `SourcePath`,
  owned `SourceEntry` and `SourceTree` construction/validation variants. Share
  admission, sorting, case-folded file/parent and UUID conflict semantics.
  Keep compatibility constructors/readers, strict external intake and output
  tree writers bounded. Source uses actual counts/bytes and checked reservations,
  cooperative checks, the real filesystem's representation and existing path
  safety. Avoid an unbounded recursive filesystem descent; preserve ordinary
  ignored-directory semantics and reject redirection. XML parser/semantic
  model internals and immutable Arc metadata remain separately classified.
* Carry the explicit policy into `compile_bootstrap_source_tree_with_policy`,
  including its internal source-tree validation and retention-budget selection.
  Existing A family/body codecs, ownership, semantic validation and physical
  profile selection are unchanged.
* Add explicit policy/checked bootstrap CF assembly, writer and publication
  variants. Source uses checked patch preflight/consumption, existing complete
  raw-DEFLATE decoder with Source accounting, owned payload/image construction,
  and checked writer buffer copies. Reopen the exact existing V8 container
  through the Source reader and shared complete decoder before publishing.
  Verify every ordered record name, packed and unpacked bytes, and the physical
  layout fields currently verified. No alternate codec or larger fixed limits.
  Keep the existing Format15 and Format16 writers/layouts, no-override publication
  and temporary guard. Check cancellations before irreversible final publication
  and through reads/writes/validation, preserving typed resource causes.
* Select Source only in the ordinary root configuration branch and bridge the
  existing cancellation flag. This does not change `--base-free`, CFE/EPF/ERF,
  normal File/SQL import/staging, CF overlay/load, export or EDT conversion.

RED/GREEN: the real CLI in an empty PATH first bootstraps the existing tiny
CommonModule fixture successfully. Its exact module file is replaced with
32 MiB+1 bytes of valid BOM-prefixed comments-only UTF-8 BSL generated at runtime.
The old explicit reader refuses that size; the old public command must fail at
the reader quota. The candidate succeeds with both CF revisions and the same
six-record inventory; independent StreamingReader, complete raw-DEFLATE and
inner V8 `text` readback prove exact original bytes and digest. Verify a later
unconsumed source refusal retains previous artifact/input, no output or temp
file remains, and no platform tool or database is consulted. Explicit bounded
API refusal, typed checked cancellation and writer/reopen failures are additional
controls. This is not proof of all remaining arbitrary semantic-model, writer
or backend allocation frontiers.

Measured component receipt: [ordinary bootstrap Source policy](evidence/public-ordinary-bootstrap-source-policy.md).

## B2.2: ordinary `--base-free` bootstrap through the stage compiler

This is the distinct ordinary Configuration command
`cf bootstrap --base-free --platform <version> <source-dir> <output.cf>`.
It already calls `mssql::base_free_cf::base_free_patch` and the actual
`empty_stage::prepare_empty_stage` compiler, whose descriptor/body writers
are shared with database staging. Keep that compiler's own complete native
descriptor graph, module/body family dispatch, duplicate-row diagnostics,
root/version/versions, target version, unpaged Format15 selection and
deterministic sorted output. Do not route this command through the limited
B2.1 standalone compiler or manufacture a base/SqlClient.

Traced concrete limits: the stage's current `source_listing::walk` has no
fixed byte/count quota; graph/listing/metadata parser allocation internals
and some semantic body encoders remain separately classified. However, the
stage dispatcher `compile_mssql_source` selects `compile_source`'s old
512 MiB source/prepacked quota, and `compiled_entry_body`/module body
extraction copies the resulting payload. `base_free_patch` rebuilds each
entry through a bounded `StoragePatchOutcome`, then the bounded patch's
entry count/retention factor. `publish_bootstrap_patch_new` reconstructs
bounded payloads/images, complete inflate ratio/count and bounded reopen.

* Introduce explicit per-operation stage resource context carrying policy
  and the thread-safe root cancellation check; adapt the existing callback
  for checked compiler APIs per parallel object. Bounded wrappers/default
  callers retain their old behavior; no process-global resource-policy flag
  or policy added to a native format/version coordinate. Preserve the stage
  compiler's existing body-family coverage and order. Pass Source through
  the actual generic compiler dispatcher and raw/prepacked/module/command
  interface dependency/outcome adapters reached by it, retaining real
  unsupported/base-dependent refusals. Use existing checked payload APIs;
  no new body codec or guessed source identity. Stage failure collection
  and actual cancellations must refuse before any output exists.
* Source stage row collection takes owned payloads (no second copy of all
  rows), detects duplicate conflicting compiled entries in stage order with
  a fallible membership index, sorts the unique keys deterministically, and
  constructs Source `StoragePatch`/checked outcomes with actual accounting.
  Explicit compatibility `base_free_entries`/`base_free_patch` remain; no
  larger constants or input-ratio budgets disguise Source quota removal.
* Only ordinary Configuration `--base-free` public portable bootstrap
  selects this policy. Reuse B2.1 checked Source CF assembly, writer, complete
  exact reopen and atomic no-clobber publication; keep real Format15 address
  limits and existing profile mapping. The distinct explicit `platform-oracle`
  research feature's diagnostic substitution remains separate. No changes
  to live File/SQL/extension stage routing, EPF/ERF, overlay, EDT or export.
  Existing metadata graph/listing I/O/allocations, legacy ModuleContainer
  parser and specialized model/body encoder semantics are still frontiers;
  this is not an all-allocation-safe compiler claim.

Permanent actual CLI control: complete clean-room Configuration (all native
root section identities) plus one valid CommonModule and a CommonTemplate
of type TextDocument; first successful tiny source control on 8.3.27 and
8.5.1. Replace its BSL with 2,430,003 bytes of BOM-prefixed comments-only
UTF-8 generated at runtime. The pre-change command accepts this module:
its V8 page framing reduces the outer compression ratio below the quota.
Retain that control and replace the template's actual native raw
`Ext/Template.txt` with equally long repeated UTF-8 text. The old command
must refuse a genuine fixed compression quota while the tree itself is valid.
Candidate keeps the eight-record inventory and exactly matches complete inner
V8 `text` bytes and digest, and raw template bytes, from Source outer DEFLATE
readback, without a native tool, input override or a second compiler.
Explicit bounded decoder must still refuse the measured template ratio.
A late invalid descriptor, duplicate
conflict, writer refusal and cancellation leave previous artifact and source
unchanged, no new output or temporary residue. This small high-ratio RED avoids
new >32 MiB laboratory fixtures during the disk-reserve condition. The previous
A actual >512 MiB compiler proof remains a dependency; do not claim public
>512 MiB/base-free large-file proof from this smaller route control.

Measured component receipt: [ordinary base-free bootstrap Source policy](evidence/public-base-free-bootstrap-source-policy.md).

## B2.3: ordinary main configuration base-free database staging

The live File and PostgreSQL `infobase config import` routes share
`file_infobase::plan_stage_on_target` and currently call the compatibility
`base_free_entries`. MSSQL `stage_source_objects_base_free` (also used by
ordinary `infobase config import`) separately invokes bounded
`prepare_empty_stage`. Both miss the already reviewed Source family/codec
behavior in B2.2.

Select Source explicitly for these normal whole-configuration base-free
adapters in portable builds. Reuse the existing checked stage resource
context, exact row inventory, duplicate checks, sorted File/PG entries,
original MSSQL row order, native multipart representation and existing
strict export/readback guard. Propagate cancellation before any stage
publication; do not reclassify resource failure as a semantic compiler
fallback. Keep the bounded compatibility entrypoints and research-only
oracle route separate.

The actual high-expansion TextDocument from B2.2 is a compact RED witness:
the previous File/PG shared planner and MSSQL script-only path reject its
complete valid bytes in the bounded raw codec inverse. The lasting public
tests create two own disposable File targets for both selected runtimes and
stage/read back the complete text, then apply/export and repeat. A separate
MSSQL script-only run uses the actual bulk writer with strict verification
and independently reads its complete BCP payload. Live SQL acceptance is
separate and must use fresh owned targets. Negative controls retain the
previous database stage/backup and existing output on late malformed source;
bounded codec tests keep their existing ratio refusal. No >512 MiB source
or large new laboratory cache is necessary for this measured witness.

The first Source-enabled execution exposed a second real quota after
successful staging: the initial publication planner's pure TextDocument
validation still calls the compatibility decoder. It only needs to prove
the complete raw stream and retains packed bytes. Use the same shared
Source streaming verification without materializing the plaintext; keep
explicit compatibility decoding and all other template-kind validators
unchanged. Corrupt/trailing/truncated streams still refuse.

This slice removes the implicit ResourcePolicy selection at those exact
base-free source adapters; it does not lift semantic encoder limits, make
all existing BTreeMap/listing allocations fallible, change partial/selected
import or enable existing-base CF overlay, CFE/EPF/ERF or export frontiers.
Do not claim the entire compiler resource policy complete based on B2.3.

## B2.4: ordinary existing main configuration database staging

The existing File/PostgreSQL full XML planner rebuilds a CF from the target
rows, compares the edited source, compiles changed objects with the offline
staging adapter, repacks the image and verifies the edited tree before reading
back rows. Its companion MSSQL existing stage has separate live adapters.
These paths have independent compatibility resource selections. The sealed
existing-base RED is recorded in [the receipt](evidence/existing-template-source-policy-red-20261203.md).

Carry explicit Source resources at the ordinary main configuration adapter,
through checked reads, the existing family dispatcher, CF image decode,
exact re-encoding and reopen, without changing retained physical headers,
absent-data attributes, ordering, version identities or representation limits.
Do not infer a resource policy from compression ratio, file extensions or
payload size. Keep bounded compatibility entrypoints for other callers;
do not silently enable extension, selected-file or research routes. Neither
compiler failure nor readback mismatch may publish a stage. A distinct
module overlay frontier must be measured before claiming that route complete.

Lasting actual File CLI controls first create/import/apply the tiny template,
then edit only the TextDocument body to the independent 2,430,003-byte
control. Require exact staged and published bytes, export and repeat; change
it again over the high-expansion base to prove both incoming and retained
payload paths. Late invalid source leaves both target and backup unchanged.
Cover the underlying Format15/16 native archive metadata and full checked
repack behavior independently. Live SQL remains a separate acceptance proof.

## B2.5: existing main module-only overlay

The module-only `load_plan` deliberately preserves existing native module
headers and info rather than recompiling an unrelated form or metadata body.
Selecting Source for compilation alone does not remove the bounded overlay
writer's refusal of an unrelated, valid high-expansion retained body. The
checked component RED changes a small module and versions while retaining
the 2.43 MiB native-framed body; the old repack refuses 200:1 compression.

Add explicit policy-aware overlay and codec entrypoints with a typed
resource failure and no Source fallback to compatibility packers. Use the
same preflight target and base identities, exact image digest, checked
copies, full packed/plain validation and atomic reopen-and-publish. Do not
change native module info/header semantics, generation allocation,
or the format's genuine addressability limits. Select this at the ordinary
main existing module-only adapter. Explicit compatibility, CFE, EPF/ERF and
unmeasured managed form module packers keep their own tracked frontiers;
never discard a form or metadata property to fit an unsupported writer.

The lasting File test first publishes the large TextDocument and a native
clean-room CommonModule, exports the canonical tree, edits only its BSL,
then checks the full staged template, applies, compares both module and
template bytes and repeats. Both selected platform profiles are required.

## B2.6: ordinary main CF load and infobase configuration save

Select Source for the normal public `infobase config save` adapter on all
three backends, while retaining bounded compatibility for the historical
row-source/research function. Validate selected stored rows, complete native
frames, ordered headers and output reopen before publishing. Preserve the
existing ordinary Main/Database selection, output alias refusal, overwrite
behavior, exact source/backup invariants and cancellation. A File integration
test on both profiles shall save a high-expansion staged body, apply, save the
active body, stage a second edit, and verify that `--db` still saves the prior
active rows. Compare every selected packed part and logical archive entry.

Select Source for public `cf load --base` only when checked native archive
identity provides affirmative main-configuration proof (`root`, its named
Configuration descriptor, `version`, `versions`). Keep external carriers,
unmeasured layouts and explicit compatibility APIs bounded; do not infer
archive kind from an extension or resource failure, and do not fall back
after a typed interruption/allocation error. Check the full retained and
changed row graph, native header preservation, and failure-before-publication
with high-expansion module-only and compiled edits in Format15 and Format16.
Index/sidecar publication must also preserve the old bound index and output
state on any Source resource or publication failure. Live SQL save acceptance
and other distinct source frontiers remain required.

## B2.7: Configuration source scalar validation and text rendering

The typed Configuration model is passed to the Source root writer, but its
legacy validator still unconditionally applies `MAX_CANONICAL_TEXT_BYTES`
(1 MiB), and its property tuple is assembled from intermediate growing owned
strings before the checked text sink. This is an inherited compatibility
quota, not a measured native brace-string or CF representation field.

Propagate the selected policy to the scalar and localized-content checks:
the bounded entrypoint retains the identical limit and diagnostic; Source
retains actual native/reference/value and language-identifier admission,
nonempty/duplicate language checks, same exact escaping and field ordering.
Do not relax the separate unmeasured language identifier length rule as a
side effect. Emit the same tuple directly to the checked text sink in the
same 61-field order, including localized strings, role references and mobile
permission descriptions, without creating whole extra copies of the large
quoted/localized content. The sink still propagates allocation/cancel errors
before artifact publication. The input/reference graph and native encoding
stay unchanged. Further intake and collection allocation frontiers remain
separate from this specific scalar-writer change.

Observe the previous Source refusal at 1,048,593 UTF-8 bytes on an authored
comment and localized content model. Prove exact complete escaped bytes,
full tuple shape and bounded rejection; compare ordinary Source and bounded
output byte-for-byte, including mobile permission descriptions and role
references. Component encoding of a large model does not by itself prove
native application acceptance of every platform property length: an actual
public cycle and platform evidence for specific authored values remain
separate when required.

The File lifecycle exposes an independent existing-state boundary after the
first large source publication: the root header/Version patch does not carry
even a supported `DetailedInformation` edit, and the strict export comparison
correctly refuses the second import. Extend the existing root patch only at
the measured localized text coordinates shared by the native reader/writer,
with exact root class and tuple revision/arity, complete counted list and
typed source validation. Missing fields retain the base; explicit empty ones
replace their list with the native empty list. Other root fields, children,
and footer retain the existing patch semantics. The typed bootstrap writer's
old brief/detailed order also differs from the proved native physical order;
correct it using the schema-owned coordinates (4 detailed, 5 brief). Do not
relax strict readback. Both selected File profiles must import/apply/export
the large localized text and repeat for a second edit of their canonical
export; separate live SQL and native property-length acceptance remain open.

After corrected staging the existing shared apply admission still refused
the changed descriptor, since its display comparator permitted only header
synonyms/comments while the restructuring checker correctly classified these
properties as harmless (native per-property probes, restructuring-check S1
matrix p6). Admit the same five **exact** tuple slots through the shared
descriptor-only comparison, only after full root shape and footer validation;
both old/new localized lists must validate, every other slot and child graph
remains bound to the existing comparator. Do not turn an arbitrary harmless
check verdict into a copy authorization. Do not write registry information
for these descriptive fields; preserve the ordinary service epoch and
active/stage/data/schema checks. No native platform-dependent apply.

## Follow-up task 6e: fallible ordered V8 claims

Replace the infallibly growing ordered map in `ClaimIndex` with an AVL index
over an append-only node arena. Stable arena handles provide claim order as well
as links; rotations update links, never claim order. A one-node reservation
using `Vec::try_reserve` precedes every insertion, including the file-header
claim. After a successful reservation the append and rotations allocate
nothing. A failed reservation returns `StorageBuildError::AllocationFailed`
for the interval claim index, leaving its previous state intact. Both policies
use the same path; explicit bounded quotas and the existing order of container
validation and cancellation checks do not change.

The index only stores positive, disjoint, already validated physical ranges.
Ordered search prunes the subtrees that cannot intersect the candidate; if
several claims intersect, choose the earliest appended claim, not the nearest
address. This preserves repeated-address ownership and overlap diagnostics,
including candidates intersecting a predecessor and multiple successors. With
`n` claims and `k` intersecting ranges, insertion and disjoint search are
`O(log n)`, a conflict search is `O(log n + k)`, and storage is `O(n)`. There
is no sorted-vector shift, linear full-index scan, new page ceiling or extra
representation quota. The arena grows with actual claims, not possible pages
in a sparse file.

Evidence: compare diagnostics to the former insertion-order linear oracle;
inject deterministic reservation failure before inserting a claim and confirm
that the error is typed and the former diagnostics and state survive unchanged;
check tree balance and reachability after ascending, descending and permuted
large claim sequences; generate fragmented Format15 and Format16 containers
with physically non-monotonic page links and verify full index and data bytes
under both policies. Measure the fragmented control rather than declaring
success merely because the crate builds. This remains a specific allocation
frontier: even when proven, it does not make B1 an all-allocation-safe Source
reader claim.
