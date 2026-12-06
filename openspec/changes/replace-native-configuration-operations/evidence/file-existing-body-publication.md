# Existing File body publication

This increment adds a real existing-configuration path. It is not completion of
the structural, registration, dynamic, removal or extension transitions in #817.

`portable::check_change` supplies complete validated row parts to the existing
shared apply-check Inputs/RowProvider rules. It does not invent a SQL client or
replace existing metadata with first-load bootstrap. Copy-ready module assets
use the same payload framing validation as bootstrap, selected by the typed
asset codec; a managed form's FormModule role is not mistaken for a Module codec.

`portable::plan_change` receives an opaque backend context constructed by a
reader in this crate. The File reader uses the held writer descriptor, reads
main and extension DBNames Node allocations and actual registration records,
and binds its facts to the full physical source identity. The immutable plan
retains this binding separately from its configuration fingerprint. A saved
context cannot be rebound to a fresh semantic snapshot after unrelated tables
change. The public executor checks both identities before publishing.

The measured body transition keeps every staged header, consumes ConfigSave,
preserves schema and Params, and advances MobileVersions using the existing
native ring helper. Config, service and schema records still publish together
in one verified private File generation. Repeat with no stage is read-only.
Transitions that require unimplemented metadata/cache, registration, lifecycle,
dynamic or deletion work are refused before returning a publishable plan.

## Failing-first evidence

- An existing common-module code edit failed under the old first-only path;
  the real File executor now publishes the edited module and mobile version.
- A malformed staged module containing one arbitrary byte previously published
  successfully. The shared framing callback now refuses it before any write.
- Removing the public executor's context-binding check made the stale-context
  regression publish successfully. Restoring the check preserves the complete
  file and previous backup. The test changes an unrelated physical table while
  proving the semantic configuration fingerprint remains identical.
- An actual Node allocation is read from DBNames rather than assumed absent;
  until a typed registration transition is implemented, that case refuses and
  preserves the complete file and previous backup.

## Completed verification

- `cargo test --locked -p ibcmd-config-apply -p ibcmd-restructure-engine
  -p ibcmd-apply-check -p ibcmd-restructure`: 598 passed, no failures. The seven
  pre-existing ignored tests require private reference exports, a live SQL
  corpus, or an explicitly selected disposable PostgreSQL clone.
- Root `file_infobase::` integration suite: 24 passed, no failures. The new
  platform-free CLI regression runs the complete code-edit cycle on both
  8.3.27 and 8.5.1, checks schema/Params preservation, backup contents and
  read-only repeat. The 8.3 test combines the retained native 8.3 empty root
  with the clean module; the 8.5 first export matches the retained tiny oracle.
- Six private candidate export/edit/import/apply/export/repeat cycles passed:
  tiny, nondefault properties and two catalogs plus a document on each profile.
  All 66 recorded process steps exited zero. Every modified XML tree differs
  from its pre-edit export only in the intended BSL statement. Sixteen SI
  payloads, DBNames, DBSchema and application descriptions/indexes are unchanged.
  These runs invoke no native executable; they are candidate workflow evidence,
  not a newly measured native apply of the same edited file.
- All four changed crates pass all-target clippy with `-D warnings`. Changed
  Rust files pass rustfmt, the policy guard passes, and the OpenSpec change
  passes strict validation. The integrated merge gate remains the parent's
  responsibility after independently reviewing and combining the increments.

The first private 8.3 run reused its original pre-first-import source and the
existing import patch verifier refused Configuration/CommonModule descriptor
differences before writing ConfigSave. Its receipt is retained separately.
The completed six-case workflow edits a fresh export, without disabling any
verification. Acceptance of that original source is not claimed as fixed.

## Policy inventory

Two new production files each contain one exact empty native `deleted` marker
comparison. These are protocol rules (strict UTF-8, optional BOM and whitespace,
exact `0`), not named application-object exceptions or metadata slot indices.
The checker removes only this validated empty marker from staged inventory; the
planner consumes it rather than publishing it as a configuration row.

- `portable/check.rs`: `name-special-case`, fingerprint
  `f51fa653a2530554d2d3bdbb372187a86af8adae714ca650e01ce76cb67e803a`, count 1.
- `portable/change.rs`: `name-special-case`, fingerprint
  `ff2573186b2f4f8cb689082ac874176eeda84f868345bd823c03664f0ad6a2ca`, count 1.

Only these two reviewed records were appended. Every prior baseline record was
preserved. The extracted bootstrap helper adds no policy occurrence.
