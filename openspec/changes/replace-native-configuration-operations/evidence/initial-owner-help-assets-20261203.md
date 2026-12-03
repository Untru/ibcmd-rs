# Initial owner help bodies — Catalog and Document

The public combined Coverage fixture contains a catalog help page with an
embedded picture on both target platforms. Four independently staged native
controls (8.3.27.2214 and 8.5.1.1529, English and Russian configuration locales)
contain the same 506-byte inflated help row, SHA-256
`f4cec72fa315a262a4154191ba02fe8bfed4ba912aaeb5fbbe540f088b9845a4`.
Its shape is a BOM, marker 5, counted named pages, then counted named files
with file marker 1. Native base64 uses CR CR LF line wrapping. Existing
`HelpProps::catalog_entry` and `document_entry` encode the measured native
property 0 before the generated Ref property for these owners.

The bootstrap test reconstructs the framing from the publicly generated
Coverage page and picture and admits it for a catalog and a document in one
configuration on each profile. The existing owner-specific HTML link handling
is outside the raw row planner; the test does not assert that a source HTML
file is byte-identical to its native stored HTML after that transformation.
The staged row remains unchanged, the schema and names are unchanged, and
the only changed service record is the expected HelpProps entry. It also
refuses an inconsistent count, duplicate names, malformed base64 and trailing
text, and accepts a highly compressible legitimate page above a 200x ratio.

The shared Help decoder uses the complete family grammar: root plus one
base64 wrapper, optional BOM, and existing canonical padding checks. It
accepts the native line breaks without inventing a plaintext size or
expansion-ratio ceiling for ordinary apply; the caller checks the complete
compressed stream. The route is owned by the source asset registry, not by
an object name or a hard-coded suffix. Other owners' HelpProps effects remain
to be measured before admitting their help bodies.

RED: `cargo test --locked -p ibcmd-restructure-engine --test bootstrap
initial_catalog_document_help_bodies_preserve_native_help_reference` on the
test-only change refused first-application Help service generation.

GREEN: all 169 bootstrap tests, all 135 compiler-families library tests,
Clippy for both crates and the unchanged physical-adapter policy guard.
This covers the body and the metadata help reference, not rebuilding the
platform's `Files` help-search indexes (`userDocs`, `userVocabulary`,
`userPostings`); the index and other unmeasured owner/layout cases remain
explicit open autonomy work.

## Independent review follow-up: decoded attachment size

The initial shared decoder still constructed the neutral canonical `Asset`,
whose API intentionally caps one asset at 32 MiB. Review reproduced a valid
33 MiB attachment rejection (`actual 34603008`, maximum `33554432`). The
ordinary bootstrap now calls the shared complete Help grammar visitor with a
base64-validation sink, not `Asset::new`; it does not allocate the decoded
attachment. The bounded canonical materializing API retains its own contract.
Path-segment safety, unique names, complete count/marker checks and canonical
base64 padding are common to both visitors. The valid fixture uses an in-memory
compressible generated attachment (stored row under 1 MiB), rather than
introducing a large file into the corpus. RED was the exact asset-size error;
GREEN accepts the staged row. Integrated 181/181 bootstrap tests, 135/135
compiler-families tests, Clippy and the unchanged-occurrence policy guard pass.
