# Compiler resource policy proposal

Status: proposal only. No production change or new acceptance claim is included.
Task 6d requires scope approval before implementation. The approved CAS component
and its allocation correction remain the implementation base.

## Reuse and API boundary

Reuse `ibcmd_core::source_policy::SourceOperationPolicy::{Bounded, Source}`.
It already separates ordinary bounded construction/deserialization from a source
operation without fixed graph-size ceilings. Do not introduce a second policy,
put it into serialized data, infer it from a descriptor or overload a native
format/profile selector with a memory policy.

Existing explicitly bounded constructors, budget APIs and serde paths retain
their behavior. Add source-policy/owned variants backed by the same invariant
validators. Normal adapters explicitly select Source and propagate it through
intake, compilation, patch/image construction and publication. Callbacks retain
the existing core owned-API shape: `&mut dyn FnMut() -> Result<(), StorageBuildError>`.
Root adapters bridge the existing cancellation flag. No new external dependency
or production cancellation dependency is needed if callbacks are propagated.

Proposed API names, subject to owner approval:

* `StoragePatchOutcome::compiled_with_source_policy(bytes, policy, check)`;
* `StoragePatch::from_owned_entries(entries, policy, check)`;
* checked/fallible patch consumption and digest variants, preserving the old
  `into_compiled`, `preflight` and `sha256` signatures as compatibility APIs;
* source-policy text, opaque metadata and multipart constructors; old `new`
  and bounded serde continue using the same validation in Bounded mode;
* `compile_source_with_policy`, `compile_overlay_with_policy`, bootstrap and
  module-overlay equivalents; existing bounded variants remain available;
* policy variants of the existing family writer entry points and bootstrap graph
  construction. Native encoding, UUID allocation, child ordering and suffix
  routing stay in their current owners.

Core patch validation must still detect duplicate `(key, part)` destinations,
conflicting counts, blockers and exact supplied order. Fallible reserved indexes
replace infallible growing BTree collections where needed; no duplicate codec.
Any final canonical order uses an allocation-free sort with an explicit tie/
duplicate argument. Retained-byte accounting includes actual owned capacities,
not only lengths. A Source payload with spare capacity must not evade a caller's
separately selected bounded budget.

Per-value owned strings/metadata must move their String/Vec buffers without an
infallible shrinking allocation. The old exact-capacity bounded path and serde
shape stay unchanged. Fallible cloning and checked hashing must be propagated
when a normal route retains or copies a newly large value. Resource errors and
interruption must remain distinguishable from malformed native input.

## Classification inventory

| Boundary and owner | Classification / proposed treatment |
| --- | --- |
| core StoragePayload 512 MiB | Compatibility quota; reuse existing owned payload constructor in Source mode. |
| core patch 262144 entries / 512 MiB retained | Compatibility quota; share invariant validation with a checked Source path. |
| compiler source/prepacked 512 MiB | Dispatcher quota; remove only from the Source operation path. |
| bootstrap retention factor 4 / root factors 2 | Input-ratio budgets, not native limits; Source uses actual checked accounting. |
| StorageName/StorageKey 1024 UTF-8 bytes | Model quota, not proven native wire rule; Source retains nonempty/control/UTF-8 invariants without this quota. Backend filename checks remain separate. |
| provenance / patch reason 4096 bytes | Diagnostic/provenance quota, not native storage capacity. Separate Source construction from bounded serde; preserve attribution and nonempty/control rules. |
| opaque attributes/header 1 MiB | Neutral model quota. Owned Source construction preserves every byte; adapter-owned header grammar and actual wire lengths remain required. |
| multipart 65536 parts | Neutral count quota; preserve nonzero count, index < count, consistent counts and ordering. Existing u32 representation and adapter conversions remain checked; no claim that every adapter supports multipart. |
| compression identifier 64 / artifact-profile identifiers | Existing identifier/codec admission policy; do not relax or admit unknown encodings/profiles as a side effect. Classify separately before any change. |
| graph/suffix-list 262144 entries | Inherited patch cardinality quota; Source graph construction uses actual input and fallible indexes. |
| StorageSuffix 16 bytes and lower-hex syntax | Length rule lacks established writer proof here; lower-hex route semantics remain. Leave length unchanged pending owner/writer classification, never infer it from SQL filenames. |
| SQL FileName 128 UTF-16 units / ExtName 255 | Actual measured column representation; preserve in schema owner and backend admission. |
| File header/field/index widths and CF15/16 addresses | Actual representation; preserve complete codecs and checked conversions. |

## Traced production paths

The two dispatcher files alone are insufficient. The following boundaries need
explicit approval as one complete scope, or as separately reviewed increments.

1. `ibcmd-core/src/storage.rs` and `storage/owned.rs`: policy constructors,
   patch invariant reuse, capacity accounting, checked consumption/hash.
2. `ibcmd-compiler/src/compiler/{mod,overlay,bootstrap,root}.rs`: request limit,
   compiled outcomes, bootstrap patches and source-derived retention factors.
3. `ibcmd-compiler-families/src/compiler/graph.rs` and family outcome construction
   in `{assets,business_object,commands,modules,form,services,simple,utility}.rs`:
   mechanical resource-boundary propagation only; no descriptor/body change.
4. Root `src/{load.rs,load/compiled.rs,commands/cf.rs,extension/build.rs,
   mssql/base_free_cf.rs,mssql_extension_load.rs,mssql_extension_tree_load.rs}`:
   explicitly select Source, reuse current module/tree/offline compiler paths,
   keep source verification, profiles, namespace and base bindings mandatory.
   `mssql/offline_compile.rs` is read for call-chain coverage; its process-global
   compiler state is not replaced with a fake backend or fabricated base.
5. Newly discovered input frontier:
   `ibcmd-xml/src/source_tree/{mod,reader}.rs`. Default reader limits are
   65536 files/directories, 32 MiB/file and 1 GiB total. SourceEntry has a 256 MiB
   ceiling; SourceTree has 524288 files and 32 GiB. Path rules also impose depth
   64, component 255 UTF-8 bytes and path 4096 bytes. Normal tree load reaches
   these *before* compiler's 512 MiB check. Propose explicit Source variants
   reusing path safety, no symlinks/reparse redirection, complete enumeration
   and actual IO errors; classify filesystem representation separately.
6. Newly discovered output frontier:
   `ibcmd-cf/src/{bootstrap,overlay,archive,payload}.rs`, with writer call-site
   audit. They reconstruct bounded payloads/images and use ResourceLimits
   (including fixed ratio 200 and aggregate factor 4). Source operations need
   an explicit actual-input path through the same complete codec; old caller-
   selected bounded decode APIs stay unchanged. Stream termination, hashes,
   headers, address conversions and atomic output publication remain required.
7. `ibcmd-module-blob/src/{raw,module}.rs`: reuse existing packers. Add callback/
   fallible IO variants if needed so an unbounded compiler does not merely move
   the abort/cancellation gap into DeflateEncoder<Vec> or whole-buffer hashing.

File main import and SQL extension routes share these compilers; offline CF routes use
the same patch builders. This does not implement a new File/PG extension write
route or lift any unrelated family/profile admission guard.

The verified call chains are:

* SQL extension module selection: `mssql_extension_load::bounded_module_overlay`
  -> source-tree reader -> `compile_extension_module_overlay` -> stage planner.
* SQL extension whole-tree fallback: `mssql_extension_tree_load` ->
  `load::compiled::compile_edit` -> `mssql::compile_source_rows_offline` and the
  existing stage writers -> owned proposed image -> stage planner.
* File main import: `file_infobase::plan_stage` -> `mssql::base_free_cf` for the
  first source load, or `file_infobase::load_onto_target` -> `load_onto_base` for
  an existing configuration. Keep the held File lock and unchanged stage on
  compilation failure. This is not a File extension-load capability.
* Offline CF bootstrap/overlay: `commands/cf.rs` / `src/load.rs` -> bootstrap or
  overlay compiler -> `ibcmd-cf` assembly/overlay -> current atomic writer.

Adjacent semantic models also have quotas (for example DCS depth/node and core
DCS/asset byte policies). They are recorded as an additional frontier, not
silently removed in this compiler/neutral-storage component. No claim of a
completely unrestricted product is justified while any reachable frontier is
unclassified or still selects a compatibility quota.

## Atomic implementation and review sequence

A. Core owned/policy patch construction, pure source/overlay entry points and
family/bootstrap/graph propagation. Run the real dispatcher and overlay boundary
REDs first. Prove complete inventory, exact ordering and generated byte
equivalence, including collision/duplicate/refusal controls. Keep this useful and
reviewable without routing an incomplete Source path into public commands.

B. XML intake, CF materialization and root normal caller selection. Prove the
complete module and whole-tree chains with the existing writer, source guards
and atomic publication. Do not bypass an intake failure by making a malformed
fixture or manually fabricating canonical state. Only this step can establish
that the traced normal chains no
longer select the former implicit quotas. Remaining semantic model/representation
gaps stay explicit and open.

Each increment needs its own scope approval, red/green evidence and independent
review. This proposal author owns the listed resource seams only; parent retains
main apply planning/backends and current integration. No vendor/schema JSON,
body grammar, source-verification override, native launch or cache cleanup.

## RED/GREEN design

After scope approval, introduce any new policy entry-point as a thin delegation
to the current implementation before implementing Source behavior. Then the
permanent test can compile and fail at the real old quota through the exact new
entry-point. A missing-method compiler error, unsupported axes, early bounded
fixture construction or a renamed test calling a different semantic route does
not count as RED. Bounded controls remain separate after Source is implemented.

* **Source dispatcher:** use existing supported axes (XML 2.20, storage profile
  `storage:mssql-config-configsave`, absent unsupported selectors), a valid
  target and RawDeflated source of 536870913 repeated bytes. That byte-only
  packer accepts arbitrary bytes. Old failure must be the exact source-size
  quota, not profile/metadata/fixture intake. Green verifies complete inflated
  bytes/digest using a streaming reader; the compressed output is small.
* **Compiled payload:** use a valid matching-family/provenance PrepackedSource
  borrowing >512 MiB directly, not StoragePayload::new (which would fail before
  the dispatcher). Old error is PayloadTooLarge at compile entry. Green checks
  every byte and digest, with only a bounded number of concurrent large buffers.
* **Overlay cardinality:** compile 262145 unique valid requests with tiny bytes,
  exact provenance and supported axes through the actual overlay entry point.
  Expect old TooManyEntries at target 262145. Green preserves supplied order and
  complete count; duplicate/collision cases remain errors.
* **Bootstrap graph:** construct legitimate validated identities and lower-hex
  suffixes within the current suffix grammar. Cross the graph and suffix-list
  count boundaries separately; do not use a >16-byte invalid suffix. Compare
  complete inventories/canonical order, duplicate routes/generated UUIDs and
  missing references through the public graph APIs.
  Use the existing `CanonicalConfiguration::new_with_policy(..., Source)` and
  `validate_configuration` before collecting identities, so an earlier canonical
  quota is not mistaken for the graph's quota. A large neutral suffix-list API
  test does not establish that a native family emits that many suffixes; the
  complete-graph control uses actual supported object routes instead.
* **Per-value policies:** test name/key 1025 UTF-8 bytes, metadata 1 MiB+1,
  provenance/reason 4097, multipart 65537 under the Source constructor. Bounded
  constructors/serde must keep their former refusal. Empty/control strings,
  zero counts, out-of-range parts, conflicting counts and backend 129-UTF16
  filenames remain refused for their real invariant/representation reason.
* **Intake/output chain:** a public source file beyond the old 32 MiB reader
  default and a highly compressible complete CF payload beyond ratio 200 expose
  the separate boundaries. Only use the existing correct source/container
  builders; full raw stream, exact source bindings and unchanged output/backup
  on bad/trailing/cancelled/stale inputs remain necessary.
* **Resource failures:** controlled cancellation before/mid hash/compile/index
  loops, checked arithmetic/try_reserve overflow, and retained spare capacity.
  Any allocator fault injection stays in its own integration subprocess; another
  crate's unsafe boundary is not weakened without separate review.

Large inputs are generated at runtime, serialized where RAM requires it and
never committed as large assets. Laboratory evidence goes to a new owned F:
directory. No Cargo/native run has been made for this proposal. Free E: space
must be checked again before implementation builds; no duplicate parent CI.


## Component A implementation path inventory

The Source choice is explicit at the new pure compiler APIs. Existing compiler
entry points retain Bounded; no root command, source-tree filesystem reader or CF
archive caller selects Source in A.

* Core `storage.rs` and `storage/owned.rs`: owned scalar/metadata/multipart and
  patch construction, shared invariant validation, actual retained capacity,
  checked digest, preflight and consuming compiled output. Serde remains bounded.
* Compiler `mod.rs`, `overlay.rs`, `bootstrap.rs`, `root.rs`, `version.rs`,
  `versions.rs`: additive policy entry points and forwarding. Bootstrap uses the
  existing XML `decode_source_metadata_envelope_with_policy` only for its
  Configuration envelope when the new caller explicitly selects Source. Its old
  Configuration decoder and registered family codecs remain unchanged. This
  narrow A propagation does not select Source in public intake routes.
* Compiler-families `compiler/graph.rs`: fallible inventory indexes, canonical
  sorted output, cancellation, checked inventory validation and binary lookup in
  the existing sorted keys with the identical owner check.
* Compiler-families direct outcome writers
  `families/{assets,business_object,commands,form,modules,services,simple,utility}.rs`
  use the same native codecs; additional
  `{catalog,document,exchange_plan,business_process,task,subsystem,enum,report,
  data_processor,settings,charts,registers,recalculation}.rs` wrappers only forward
  the caller's policy through the existing private profile and source coordinates.
* Module-blob `{lib,raw,module,v8_container}.rs`: checked IO, owned headers/data,
  callback hashing and the existing DEFLATE/Format15 writer. The caller's old
  compression level remains explicit. V8 `writer.rs` changes only Format15
  reservation/error conversion, preserving layout, padding, sentinels and bounds.
* Compiler `resource_policy_tests.rs` is test-only. Large payloads are generated
  serially at runtime; no large assets are retained in the repository.

Intermediate scalar/native semantic encoders retain their existing model quotas.
In particular, Source does not claim that all family body models are unbounded.
The old `ModuleContainer` importer still calls the legacy Format15 reader; its
page overlap traversal is quadratic and its owned decoding has not been replaced
by this writer/resource increment. Large ModuleText output verification uses the
existing StreamingReader and exact complete text, rather than that legacy reader.
A replacement importer requires identical admission/error semantics, not a second
parser or silently relaxed validation. These seams remain open alongside B.

## Component A independent-review follow-up

The follow-up retains the explicit A/B boundary. Source identity projection owns
its vectors and kind strings through checked reservations; the validated XML
envelope is moved rather than deeply cloned. Source child, route, form and
membership inventories use checked borrowed indexes and allocation-free sorting
where validation already proves unique keys. Their bounded paths retain the
previous inventory semantics and diagnostics. UUID lookup formats the existing
Display into fixed stack storage; it introduces no UUID grammar or decoder.

MetadataKind and GeneratedTypeKind privately retain String storage so a checked
clone does not require an infallible boxed-string shrink. Actual retained
capacity is accounted for; ReferenceKind remains boxed. StorageSuffix uses the
same private ownership seam without changing its existing 16-byte grammar.
MetadataEnvelope::into_model_parts only moves already validated fields.

A checked container writer latches its first cause and reports a nonretryable IO
failure to write_all. Bootstrap adapters move the typed cause through the error
chain and distinguish operation_interrupted from resource_exhausted. Empty
checked patch operations check cancellation before and after their work.

Permanent subprocess tests isolate persistent cancellation and one-shot
allocation failures. Only the minimal System-forwarding integration allocator
module permits unsafe; the entire production families library forbids unsafe.
The test-only checkpoint and exact RED/GREEN logs precede the correction commit.
No public intake selection, body grammar, source-validation bypass or implicit
Source policy is introduced. Existing canonical model/intake validation and
intermediate scalar/body encoders remain separate resource frontiers alongside B.
