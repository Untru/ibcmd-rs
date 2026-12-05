# Normal CAS resource policy

This component removes the specified inherited payload/image, entry-count,
manifest, identity, aggregate-name, report and SQL-size quotas from normal CAS
materialization, export, registry lookup and SQL staging. It does not complete
extension activation or remove every construction/compiler resource policy.

## Production callers and shared validation

* File extension export reads the actual CONFIGCAS rows and uses the verified
  CAS visitor/materializer. The File admission profile remains 80327; removing
  a resource quota does not admit the unmeasured File 80501 cohort.
* SQL extension export and selected-stage loading use exact-prefix capture
  without an implicit row/byte budget. The existing explicitly bounded capture
  API remains available. A single empty deletion marker still requires exactly
  one row and zero body bytes.
* SQL CAS preflight and owned materialization use the same complete manifest,
  SHA, reference and DEFLATE rules as the borrowed admission visitor. Counts
  are checked against actual fields before allocation. Complete compressed
  input consumption, namespaces, duplicates, missing references and cancellation
  remain mandatory.
* Proposed extension trees use owned core payload/image constructors and the
  same exact inflater, rather than the default bounded image constructor.
  Existing bounded core constructors and deserialization remain compatibility
  policies explicitly separate from these normal CAS routes.
* Stage generation, validation, rendering and execution no longer impose the
  former 64 KiB identity, 64 MiB manifest, 16 MiB aggregate name, 262144 entry,
  512 MiB image or 32 MiB generated SQL ceilings. Buffers use checked sizing,
  fallible allocation and cancellation. Hashing, base64 and hexadecimal output
  are processed in IO blocks; those blocks do not limit document size.
* Registry lookup uses actual rows, streamed result consumption and MAX binary
  conversion. The former TOP/report/blob quotas and varchar(8000) truncation
  path are removed.

Core payloads retain their caller-owned buffers without a shrinking allocation.
Explicit retention policies count retained capacity, and legacy constructors
retain their previous exact-capacity behavior. Existing serialization, value
equality, hashes and header/provenance construction are preserved.

## Physical bounds

Read-only metadata inspection of three existing local native 1C SQL databases
found matching definitions: `_ExtensionZippedInfo` is VARBINARY(MAX),
`_ExtName` is NVARCHAR(255), and CONFIGCAS/CONFIGCASSAVE `FileName` is
NVARCHAR(128). The inspected platform builds were not inferred. The 4000-byte
blob restriction was a transport quota, not this column's physical capacity.
The previous 256-UTF16-unit filename check misread the catalog's 256-byte
`max_length`; the named schema owner now supplies the actual 128-unit bound.
ASCII and supplementary-character boundary controls cover this distinction.
The private catalog receipt is retained outside the repository; its SHA256 is
`4054f0ff8961f245a1d0181875ae5366da3f7a51294e77d4808c626d8fb13c89`.

## Regression evidence

The original quota behavior was observed red before the route changes: five
normal staging regressions failed on identity, manifest, aggregate names,
entry count and generated SQL size. Separate registry and native-field-width
controls also failed before their corrections. Replaying the original owned
materializer with the unbounded manifest decoder isolated the old retained
image/entry quotas and failed both corresponding tests.

Runtime-generated positive cases cross the former boundaries without retaining
large test assets in Git: a payload above 512 MiB, 262145 image entries, a
manifest above 64 MiB, an identity above 64 KiB, aggregate names above 16 MiB,
and SQL above 32 MiB. Malformed counts, trailing compressed data, bad hashes,
duplicates, missing references, unsupported profile admission, cancellation,
allocation overflow and stale source captures remain negative controls.

Exact commands, terminal statuses, source hashes and private laboratory
receipts are recorded in the immutable component handoff manifest.

The initial quota-component run passed 706 tests: core 230, CAS/staging 40, SQL CAS 13,
exact-prefix capture 7, extension export model 32, configuration apply 295,
root SQL extension commands 77 and public File extension export 12. Six existing
opt-in laboratory tests remained ignored. The `load::compiled::` unit filter
matched zero tests and is not counted as behavioral evidence. The all-target
clippy check covers core, schema, SQL extensions, dump and configuration apply.

The policy baseline adds only two reviewed EMPTY module records and one
reviewed context for the existing `configinfo` exclusion after fallible Vec
reservation. Removing those three additions reconstructs the exact original
serialized baseline; no previous fingerprint or count is replaced or increased.

### Allocation-failure follow-up

Independent allocation-failure testing found a remaining infallible scratch
allocation in the three stable name sorts. The permanent regression runs each
fault case in a subprocess of its own integration-test binary, on 262145 unique
shuffled rows. Before correction, the normal manifest had 17825947 bytes, the
first 2097160-byte reservation failure returned Resource, and the second such
allocation failure aborted the Windows child with status -1073740791.

All three sorts now use in-place unstable sorting after the existing uniqueness
validation. Equal names are already refused, so stability cannot affect the
canonical order. The normal and second-fault cases now return identical bytes
with SHA256 `68b126690d72e118ca63733f8a47f4c76f704181d89e6850320b2ce49589512b`,
matching the pre-correction generated manifest. The first reservation still
returns Resource. Permutation controls also compare the manifest, prepared stage
and rendered SQL, accept reordered valid mappings, and retain duplicate refusal.
The earlier real SQL transport experiment is preserved rather than repeated.

The fault allocator's unsafe code is isolated in its test module and only
forwards valid System allocator pointer/layout pairs or returns null. The package
lint is deny so that this one module can opt in; production lib.rs explicitly
forbids unsafe code across every production module. The integration-test parent
does not arm the allocator; each child disarms it before reporting and disposal.
Follow-up verification passed 41 library tests and the isolated allocation
regression, all-target crate clippy, fmt, the unchanged policy baseline and strict
OpenSpec validation. These targeted results supplement the initial 706-test run.

The same independent reviewer approved the correction after rebuilding the
original allocator probe against the fixed library. At 262145 rows, the normal
and second-allocation-fault cases return the same 17825947-byte manifest with
one matching allocation; the first-reservation fault returns Resource. The
production unsafe prohibition and isolated allocator boundary were inspected.
The final review report SHA256 is
`c7a0eeb42f84ca64cca8afaa21c3a5ce93cd812849409bf9a9f9b1ee1eea35a3`.
After integration with the current master, 230 core tests, 41 CAS/stage tests
and the isolated allocation regression passed. Final integrated CI and the
remaining policies below are separate open work.

## Own-client SQL transport measurement

A disposable SQL database with synthetic consumed service columns exercised the
real renderer and executor with an empty PATH. The own TDS backend was required;
no native platform or sqlcmd process was used. The 33587102-byte script staged
three rows, including a 16788053-byte packed body and an opaque 4001-byte
registry snapshot. Every staged byte, attribute, part and declared size matched
the plan, with server/client SHA256 agreement. Full creation/modified header
bytes were retained for the subsequent refusal comparison.

A deliberately stale registry rowversion failed with code 57100. The entire
stage, all headers and the registry remained unchanged. Ownership token,
database identity, both exact file paths and absence of other database sessions
were checked before dropping the disposable database; absence was verified
afterward. The SQL files allocated 184 MiB before that drop. This is transport
evidence for synthetic consumed columns, not native configuration validity,
activation or complete native schema parity.

## Remaining construction and compiler policies

Per-value core constructors still impose 1024 UTF-8 bytes on StorageName and
StorageKey, 1 MiB on opaque metadata, 4096 bytes on provenance, 65536 multipart
parts and 64 bytes on a compression identifier. Owned CAS materialization still
uses the name/key constructors: a logical name can pass the generic manifest
validator and then exceed that core limit. Whether native-valid logical names
reach this boundary has not been measured. The actual SQL physical 128-UTF16
filename bound must not be silently generalized to logical manifest names.
CAS currently supplies fixed small hash metadata/provenance/compression values
and single parts; those uses do not prove the generic bounds are wire limits.
These policies remain OPEN pending owner/protocol classification and shared
owned/fallible construction paths. Explicit bounded compatibility APIs must
remain separate from normal-route resource policy.

Normal source compilation can still select the bounded compiler/patch layer.
That is separate work, so this change does not establish an unlimited complete
source-load pipeline:

* `ibcmd-compiler/compiler/mod.rs` default source payload policy;
* `ibcmd-compiler/compiler/overlay.rs` patch count and retained-byte policies;
* `ibcmd-compiler/compiler/bootstrap.rs` derived retained budget and patch policy;
* `ibcmd-compiler-families/compiler/graph.rs` graph/suffix cardinality policy;
* core `StoragePatch` and compiled patch payload construction;
* root bounded-module and whole-tree compiler callers.

The following component must reuse the invariant validation with an explicit
normal-route resource policy. It must first classify the suffix representation
separately from implementation cardinality ceilings. No compiler, generated
schema JSON or vendor codec change is included here.
