# Verified source and ordinary XML export use the MXL Source policy (#817)

## Actual RED and scope

The source-only harness `dc72c1cacb9f93f8d0062dba326ded055e9ef065` ran against
sealed `b958f5af57670f8aa6c01e89a2a8640b858504c5` / SHA-256
`f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`,
fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`, File
8.3.27.2214, no native operations. `create` returned 0. The verified public
`infobase config import` returned 4294967295 with the following diagnostic
before writing ConfigSave:

```text
MXL decoder [mxl.decoder.binary-container]: native MXL codec rejected data:
native payload codec rejected data: payload resource limit rejected input:
decoded payload ratio 5865472/29296 exceeds the configured maximum 200:1
```

The exact generated fixture comprises 4,500 ordinary one-cell rows, with
2,048 ASCII characters in each cell except a short first cell. This is an
authored, valid SpreadsheetDocument under the ordinary compiler grammar,
not a fabricated compressed payload. The stage compiler already selected
Source, but its independent verification reached the bounded exporter.
The immutable local receipt's SHA-256 is
`c499168c87833890c2b4431c630b776d40564ddd79fdc7c82dc96242f1fa33ea`;
cleanup inventoried and removed 9 files / 24,081,641 bytes, and the exact
owned case directory was absent. The 8.5.1 case was not started after RED.

The failing public File integration regression was committed first at
`938197763822dc91beb20bc7232cb2296e739793`. The old product's RED is the
actual sealed public command above, **not** a claimed execution of the new
Rust test.

## Correction

`stage_guard::compare_state` calls `export_staged_state`, whose streamed
dump context routes the SpreadsheetDocument row through `write_source_asset`
and `moxel_entry`, finally calling `decode_compatible_mxl` and the standalone
bounded `native::inflate`. Normal public `infobase config export` and
`export objects` share that same streamed source-asset path.

The correction explicitly carries `SourceOperationPolicy::Source` at these
source operation callers. The diagnostic `DumpHooks::default`, research
`mssql-dump-config`, editor/standalone/compatibility extraction and strict
profile decoder keep `Bounded`. The chart label policy remains independent.
Only the MOXCEL source-asset extraction uses the additional hook.

The new explicit Source MOXCEL decoder delegates to the existing complete
`template_payload::decode_text_source`: it validates StreamEnd, trailing
bytes, counter/allocation errors and checks cancellation during inflation.
The same compatible native framing, UTF-8, root shape, derived node count,
depth and grammar checks are used. The outline's separate historical
plaintext byte ceiling remains for bounded calls; Source uses the same
outline scanner without that compatibility byte quota. The already-typed
Source fresh compilation and retained-language paths use the same policy
when re-reading their plaintext. Cancellation checks bracket grammar and
XML conversion as well, before any source result can be published. Typed
storage errors are preserved through the codec, with the existing typed
MXL diagnostic at the dump boundary. No verification is disabled, and no
new dependence or data-derived policy selection is introduced.

## Verification still required

Source and test preparation only: Rustfmt from the installed pinned 1.95.0
toolchain, `git diff --check`, no Cargo, native platform, SQL or infobase
execution after the correction. Required targeted checks on the integrated
candidate (not yet claimed green):

```text
cargo test --locked -p ibcmd-compiler-families source_outline_retains_grammar_but_not_the_standalone_byte_budget
cargo test --locked -p ibcmd-compiler authored_spreadsheet_patch_crosses_legacy_eight_mib_limit
cargo test --locked -p ibcmd-dump moxel_exact_parity_tests
cargo test --locked -p ibcmd-dump mxl_source_asset_tests
cargo test --locked -p ibcmd-rs --test integration file_infobase::public_file_spreadsheet_import_and_export_accept_complete_large_source --no-default-features -- --nocapture
```

The compiler test checks the actual generated large row's exact decoded
bytes, bounded refusal, truncated/trailing compressed data, invalid MOXCEL
root and typed interrupted Source decode. The outline test checks the
compatibility boundary arithmetically (without creating a huge fixture)
and matching grammar acceptance/refusal. The File regression checks both
exact profile imports, physical complete body greater than 8 MiB, bounded
diagnostic refusal, independent source events and unrelated files, active
versus staged readback and retained single-cell modification. Finally rerun
the reviewed own-only File harness both profiles against a fresh clean
sealed build. The actual full lifecycle and broader large format families
remain unclaimed until those receipts and required gates are green.

## Integrated additional boundary

The failing-first public Rust regression reproduced the exact initial
import ratio error with no ConfigSave write (`67a554eff`). After the
source verification/export correction, the same regression passed import
and export but encountered the separate `invalid common resource body`
strict decoder during actual apply. The owner-bound resource validator
now uses the strict Source decoder as well (the same strict header/BOM,
trailer and MOXCEL grammar; no new dependency or relaxed bounded API).
The generated large-body compiler test already passed both strict and
compatible Source decode plus bounded, malformed/trailing and cancellation
controls. The apply planner has no mid-payload cancellation callback in
this existing resource validation; no such capability is claimed.

The subsequent public test advanced beyond the first apply and discovered
an incorrect test-only command selector, `config export --db`. That flag
belongs to `config save`, while source export reads the effective view.
The regression now verifies public staged/applied exports and separately
checks the complete actual active CONFIG row/header census during the
edit. The reviewed Python runner attests the complete active CF archive
and raw versions across staging instead of using the invalid flag. Actual
both-profile result remains pending until rerun.

The next actual retained edit (after successful initial apply and export)
refused because its Source-mode base CF reconstruction still called the
eager packed archive renderer with a hardcoded Bounded MXL decoder. The
positive main-source caller now passes its already selected Source policy
through that renderer. Existing bounded CF, external, extension, diagnostic
and research entry points retain their prior policy. No comparison rule
or XML correctness check is relaxed, and the failing retained source
regression is reused for the corrected route.

With that correction the test completed the 27 sequence and reached the
first 1529 import. Its failure named only the missing `xmlns:pal` declaration
on the authored document. The independent pinned 1529 native
`CovModernSpreadsheetTemplate` source confirms the root declaration, unlike
the 27 fixture; both authored generators now use the correct profile.
The verifier also requires actual active CONFIG and drained ConfigSave
instead of treating an effective export alone as proof of apply. No
expectation was regenerated from a candidate export.

The integrated corrected regression at `3d650f7df` is now green:

`cargo test --locked -p ibcmd-rs --test integration file_infobase::public_file_spreadsheet_import_and_export_accept_complete_large_source --no-default-features -- --nocapture`

1/1 test passed (17.16 s) covering both exact platform profiles and both
independently generated XML states. Verified initial and retained import,
complete staged and applied source readback, actual body and versions
parts in active CONFIG, drained ConfigSave, prior active rows unchanged
during staging and explicit bounded diagnostic refusal. The test's two
disposable File directories were removed by their Drop guard, and the
remaining empty owned temporary parent removed/absence verified separately.
No native invocation. The [fresh sealed full File harness](spreadsheet-source-file-harness-20261205.md)
subsequently passed both exact profiles, 52/52 public and raw steps, with
complete backup recovery and immediate cleanup. The merged root regression
suite also passed (17/17 including this test), targeted crate tests and
Clippy passed. SQL high-expansion cycles and the remaining broader source
resource acceptance stay open.
