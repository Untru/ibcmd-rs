# Read-only metadata check and held-stage integration review

The public CLI regression was red on `0098c28c8` (unsupported command).
On `af1c4d1ec`, four focused dump tests, including independently
captured native-shaped File/PG/MSSQL metadata inventory scenarios, passed.
The public `native_export_status` suite passed 17 tests (one ignored).
The tiny File fixture confirmed byte-identical database pre/postimage and
no output directory. Missing descriptors, malformed deletion flags and
counts and deletion of a still-effective row were refused.

On `6e9232d26`, the real File first-publication test additionally checked
empty, prepared and applied configurations on both 8.3.27.2214 and
8.5.1.1529, with unchanged database and backup. The shared selected
snapshot regression failed on `71ff3fe5e` for an unresolved Params
dynamic alias and passed on `6e9232d26`. The selected File test was red on
`6e9232d26` at zero versions count; it passed on `80db0781f`, including
the PG synthetic held-transaction controls for both XML profiles.

Independent review of `af1c4d1ec` identified the latter admission gaps and
the nil CF generation and cross-table case-spelling gaps in ordinary load.
The converter and actual disposable File alias test both reproduced the
CF errors on `80db0781f`; use the full integration gate to certify their
correction. The policy baseline changed only by adding an empty record
for the new checker module; no existing allowances changed.

Both-profile nil-owner graph regression on `547556884` was RED despite
matching nil service/descriptor identities. The corrected integrated
`fdb8d5ff4` passed the entire parallel dump library suite: 1,411 passed,
one explicitly ignored. The former test-only race involved legacy
global offline overlays outside the shared engine lock and a synthetic PG
listener waiting indefinitely when a competing reader refused before
connecting. The correction uses shared test serialization and a bounded
fixture shutdown without changing the production validator. The subsequent
CLI unit test reproduced a malformed-option result for the native extension
selector; the measured option registry is restored so a known, still
unsupported extension selector is expressly refused.

No native executable, real PostgreSQL or real MSSQL was invoked here.
SQL coverage is synthetic, not live acceptance. Metadata check does not
compile BSL or audit the physical application schema. Extension/managed
routes and interrupted repair are separate work.

Each test uses the fixture scratch Drop guard, including intentional RED
tests. The retained build cache on F was kept for the imminent integrated
gate, not as permanent evidence. Compact test evidence remains in the
repository. The owned temporary root contained no files on post-cycle
inspection; the empty ibcmd-rs child could not be removed by the system
policy (0 bytes).
