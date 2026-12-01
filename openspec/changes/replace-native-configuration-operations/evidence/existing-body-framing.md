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
