# Native common-picture body framing

The scalar common-resource bootstrap measurement uses a public one-pixel PNG,
empty and nonempty TextDocument/BinaryData templates, all four picture
availability combinations, Language/CommonModule/CommonForm, and a Catalog
and Document with attributes, tabular sections and owned managed forms.
Independent native 8.3.27.2214 and 8.5.1.1150 each create a fresh file database,
import this generated source, apply it, repeat the apply and export its XML.
This is oracle research, not candidate acceptance.

Both native versions store a picture body with a UTF-8 BOM and 64-column
Base64 lines separated by CRCRLF. The existing pure picture writer emits its
legacy BOM-less, unwrapped body. The reader rejected the native BOM; admitting
that BOM exposed a second rejection of the native line wrapping. The new
permanent generated-pixel test reproduced both failures before the respective
adapter fixes. Its inline payload is the public clean-room pixel, not an
application blob.

`decode_picture` now uses the existing optional-BOM parser and removes only CR
and LF from the already parsed Base64 token before calling the unchanged
canonical Base64 decoder. The writer, other asset routes and canonical
padding-bit checks remain unchanged. Double BOM, malformed envelope/dimensions,
trailing or truncated DEFLATE, extra top-level records, tab substitution and
nonzero padding bits remain errors. Publication retains the original body.

## Evidence

The private disposable measurement has eight immutable database snapshots and
complete CONFIG/CONFIGSAVE/PARAMS/FILES row headers and bytes, physical table
definitions, rows and index verification for both native versions. Each native
first apply changes 70 tables to 74. The reader reports no unsupported cells.
Its complete applied/repeat JSON is identical within each profile:

| Artifact | SHA-256 |
| --- | --- |
| Native 27 command/source/snapshot manifest | `46ffdcb0b1d0638f24d8beb8ad642b45024ac530d60b30fc8c6c84ad424c0bb2` |
| Native 85 command/source/snapshot manifest | `916336ce9a12ef97278ff5fda108413d55a008f586361594bfa7bf04ceb46025` |
| Native 27 complete applied/repeat rows | `1148cdf0420dda62025729b2f8db35c7b615c499092039de47e2456a8501943d` |
| Native 85 complete applied/repeat rows | `e08feeb44c433069b5dbb972547545c4632fd0e9ac80feb5263ee7ad9f4eaaab` |

`cargo test --locked -p ibcmd-compiler-families compiler::families::assets::tests::`
passes all 9 asset tests, including the failing-first native body regression.
`cargo clippy --locked -p ibcmd-compiler-families --all-targets -- -D warnings`,
formatting and the physical-adapter policy guard pass. No policy baseline
changes are required for this fix.

The full bootstrap resource capability is a separate increment. No complete
schema/service or native-free CLI parity is claimed by this codec fix. Native
FILES also creates GC markers and empty language-specific help-search indexes;
those observed effects remain explicitly audited in the resource work.
