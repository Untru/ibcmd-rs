# Compiler source resource policy: component A

This increment adds explicit Source-policy variants to the pure compiler,
overlay, bootstrap, native inventory and special-row composition. Existing
entry points and untrusted serde remain Bounded. Normal root commands and CF /
filesystem intake do not select the new policy in this increment.

The implementation reuses `SourceOperationPolicy`, existing family encoders,
DEFLATE and the Format15 writer. It does not add an external dependency, native
process invocation, schema JSON change, vendor adaptation or a new parser.

## Completed measurements

* Actual supported dispatcher requests process 536870913-byte RawDeflated and
  UTF-8 ModuleText inputs. A complete uncompressed-block DEFLATE Prepacked stream
  is 536963669 bytes. Content and digest checks cover the complete inputs/output;
  large cases execute serially without storing payload fixtures in Git.
* Source overlay accepts 262145 valid requests. The graph preserves the complete
  sorted inventory of 262148 rows from 131072 CommonModule routes with explicit
  module suffixes; all corresponding owner lookups are checked.
* The full XML bootstrap compiles 262145 real clean-room CommonModule documents
  plus Configuration into exactly 262149 rows. Every module is decoded with its
  exact UUID/name, names are unique, output keys are strictly ordered and checked
  patch digest matches the existing digest contract.
* Initial full-bootstrap RED was the real earlier dialect evidence ceiling in
  Configuration.xml, not a compiler count failure. Explicit bootstrap Source
  now forwards through the existing dialect and Configuration-envelope Source
  APIs. Direct bounded checks against the same root still refuse it. Registered
  family codecs and old entry-point selection are unchanged.
* Root/version/versions and a small complete bootstrap match legacy bytes and
  generation ordering. Native Format15 goldens, old/new module packing bytes,
  malformed inputs, profile/provenance refusals, duplicate/multipart conflicts,
  interruption, owned capacity accounting and checked overflow are covered.
* The checked text sink retains its first failure and requires a successful
  finish before payload construction; it cannot publish a truncated buffer.

## Local validation

The final affected-library run passed 580 tests with the default parallel
harness: compiler 161, compiler-families 122, core 236, module-blob 26 and V8 35.
All-target clippy (`-D warnings`), formatting, the staged policy scanner and
pinned OpenSpec 1.6.0 strict validation passed. No native or SQL execution was
performed for this compiler increment.

```text
cargo test --locked -p ibcmd-core -p ibcmd-compiler-families -p ibcmd-compiler -p ibcmd-module-blob -p ibcmd-v8 --lib
cargo clippy --locked -p ibcmd-core -p ibcmd-compiler-families -p ibcmd-compiler -p ibcmd-module-blob -p ibcmd-v8 --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Review and boundaries

The path inventory is in `design-compiler-resource-policy.md`. Nine reviewed
policy occurrences are appended only for the existing bootstrap family dispatch
arms whose compiler identifiers acquired `_with_policy`. Every old baseline
record and count is retained; no new production file requires an EMPTY entry.

The per-component immutable run manifest records exact commands, exits, source
and receipt hashes. Full affected library tests, all-target clippy, formatting,
policy guard and pinned strict OpenSpec validation are required for handoff.
This component does not replace the integrated parent CI or independent review.

The pure-boundary gate permits only the explicit unit-result resource-check
callback returning core StorageBuildError. All IO/adapter tokens and arbitrary
Fn/FnMut/FnOnce callbacks remain rejected, including data-result/argument and
other-error callbacks. Its collector excludes only the final test module, so
an earlier test fixture attribute cannot hide subsequent production. Bootstrap
is included in that inventory. This is the reviewed resource-check allowance,
not a backend/data-supplier hook.

Large generated compiler cases share a test-only lock, including full bootstrap,
so the default parallel test harness does not allocate all large inputs at once.
Asset sorting retains the old stable tie order using the source index, without
scratch allocation; candidate and suffix deduplication preserve exact ordering
and ambiguity refusals.

Component B remains open: normal File/SQL/offline callers, source-tree reader /
entry / tree quotas and CF image/payload/overlay materialization, including their
expansion policy. Intermediate scalar and family semantic model quotas remain
explicit; Source does not claim every native body model is unlimited. Suffix,
codec-name, profile, UTF-8, multipart and native representation rules retain
their existing owners.

`ModuleContainer` still imports through the legacy Format15 reader and packer.
Its page-overlap traversal is quadratic; the old owned decoding/packing resource
seam has not been replaced. The large ModuleText proof instead uses the existing
StreamingReader and complete content verification. This is a disclosed remaining
importer seam, not permission to weaken admission or copy another parser.

Issue #817 and the complete normal-route unrestricted-load requirement remain
open after A.
