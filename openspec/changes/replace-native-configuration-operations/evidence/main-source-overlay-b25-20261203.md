# Existing module overlay over a valid large retained body — B2.5

## Failing-first evidence

The public File test `file_infobase::existing_file_module_edit_retains_high_expansion_template`
first creates an ordinary configuration with a clean-room CommonModule and a
valid 2,430,003-byte BOM UTF-8 TextDocument, imports and applies it, exports the
actual canonical source and changes only the module BSL. Against the prior
module-only adapter at `778f98927`, the 27 import refuses its *unrelated retained*
template: `decoded payload ratio 491520/2377 exceeds ... 200:1`. The original
base-free stage and first apply had already succeeded.

The independent CF test-first `8e477220` likewise refuses a valid retained
body when changing a small module and versions in Format15/16. The fix in
`9944f1b6` carries the explicit Source policy through preflight, the owned
image, complete payload verification, exact checked digest and atomic
publication. Bounded compatibility stays explicit; an old codec cannot
silently fall back to its bounded methods for a Source request.

## Integrated ordinary main adapter

`load_plan` now selects the Source overlay only for the normal main DB route,
binds checked module text once, retains the actual native Format15 info/text
headers, rewrites the existing braced Form module field byte-exactly, and
patches the captured versions plaintext with the existing native UUID/order
rule before checked DEFLATE. Unchanged entries stay exact. The mixed
compiled-main route uses the same checked module/frame adapters. Explicit
CF compatibility, EPF/ERF/CFE and other specialized routes retain their
separate policy. Full managed form structural compiler allocation coverage
is not implied by the measured module-only field patch.

The original public File regression now passes on **both 8.3.27.2214 and
8.5.1.1529**, with native executables removed from the process environment.
It verifies exact retained template contents in CONFIGSAVE, successful
apply, exact exported module and template bytes, and byte-identical repeated
apply. Also verified:

- `cargo test --locked -p ibcmd-module-blob`: 28 unit tests and two cancellation
  tests passed, including checked versions rewrite order and unchanged fields.
- `cargo test --locked -p ibcmd-rs --lib load::source_overlay:: --no-default-features`:
  2 passed. Checked module info/header inheritance and normalized text match the
  original packed bytes; the Form module's quote-escaped frame matches exactly;
  typed cancellation and invalid Form framing refuse.
- CF/core component: 43 CF + 241 core tests, Clippy `-D warnings` and
  physical-adapter guard pass, both actual container revisions, corrupted
  output, cancellation, no-clobber, absent versions and unchanged wire/digest
  controls. Historical digest unchanged.

Live SQL and the broader existing configuration mutations remain independent
acceptance work. This small regression proves the real prior compression
refusal, not arbitrary large source or all semantic format support.
