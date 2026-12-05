# Existing-body publication framing — #817

Independent review of `d3bee861` reproduced two publication defects using
the tracked synthetic File fixtures. Neither requires a native executable.

- A CommonForm body replaced by the single byte `42`, with a corresponding
  new versions entry, was published and its stage cleared. The shared copy
  callback validated modules only; a Safe metadata role was mistaken for
  complete payload admission.
- A BOM-prefixed plain module inside a non-final stored DEFLATE block was
  published despite lacking the final block. The legacy plaintext fast path
  accepted a tolerant decoder's partial result before checking compression.

Both regressions were first observed failing in the actual File executor,
then passed after the fixes. The form test additionally covers invalid UTF-8
and an incomplete typed envelope; its positive case edits the module inside
a complete native bundle and verifies the exact retained body. The module
test covers both a missing final block and trailing junk, with a valid final
block as its control. Refusals preserve the entire source file and an earlier
backup. The File snapshot suite passes all 22 tests.

The shared provider now requires a source-asset route and complete inflation
before typed non-module admission. Managed forms use the strict envelope
reader; interfaces use their existing typed readers; picture/help/raw assets
reuse the source-asset decoder. The decoder's profile-gated API retains its
existing contract; the factored payload reader does not select writer
coordinates. Roles without typed admission remain open work for #817.

The shared initial/subsequent module helper checks complete compression
before plaintext/container classification, retaining protected text as bytes.
There is no new size cap, object-name exception or external dependency.

Private receipts: `existing-form-framing-red.log`,
`existing-module-framing-red.log`, and `existing-payload-framing-green.log`.
These checks supplement the earlier component and two-profile cycle evidence;
final integrated CI and independent re-review are still required.

The follow-up checks additionally reproduced publication of an incomplete
compressed `root` row. Descriptor/root/version admission now uses complete
inflation before comparison, so readable prefixes from the tolerant exporter
cannot authorize publication. The regression covers all three metadata roles.

The typed main-section command interface is admitted explicitly through its
existing reader even though the asset registry marks its codec deferred.
An actual File module-change regression retains that unchanged body; this
avoids refusing a valid complete import. No other deferred role is widened.

The reused Help reader also had untrusted-count preallocation: a tiny record
declaring `usize::MAX` pages/files panicked with capacity overflow. The failing
test was observed before replacing both preallocations with incremental
vectors. Existing field reads bound work by the actual input and produce an
error for missing records, with no arbitrary count limit.

Receipts: `existing-metadata-framing-red.log`, `existing-root-interface-red.log`,
`existing-metadata-interface-green.log` (24 File snapshot tests), and
`help-count-framing-red.log`.

A full stage can also repeat an existing known-role opaque body. Requiring a
new codec for byte-identical active parts falsely refused an otherwise valid
module update. The actual File regression first failed with the retained
ParentConfigurations role, then passed with exact active-preimage retention.
The guard compares every part, attributes, declared size and payload; timestamps
may move without changing its interpretation. Changed bytes or attributes
still refuse before writing and preserve the prior backup. This does not admit
new opaque bodies or classify their content. The main-section interface
positive now changes its compressed/text representation, so its explicit typed
reader remains exercised. All 25 File snapshot tests and all-target clippy pass.

Receipts: `unchanged-opaque-body-red.log`, `unchanged-opaque-body-green.log`,
`unchanged-opaque-body-clippy.log`.
