# Existing local extension bundle and named CFE preparation — #903

Base: `f4dc830bb2ac694c620b6b6052b8c953688429b7` (#898 held
extension export). Reuse the measured #817 preparation protocol from
`756187067`, `430f97558`, `7f3ff3b55`, and scalar root corrections in
`4221cab64`. This is a bounded stage-only cohort, not first installation,
activation, registration or an assertion of general structural editing.

## Current exact route evidence

- Entry-point RED recorded at `6d41bf07424bb39cef85c3b792dbebd152a9ad6d`:
  each of the two new parser tests failed (the own complete bundle import
  and the named CFE load were not served at this base).
- The original File writer refused the real 27 applied control before
  publication due to a native 56-unit filename in `FILES` beyond the old
  43-unit writer key assumption. `c2dc762daf10c4123d8480efc0d7c15be187a68c`
  recovers exactly the independently measured `80ad87eba` secondary runs
  and physical 128-UTF16-unit filename field (392-byte index key). The
  current 9/9 File index tests passed, including independent applied,
  staged and mixed controls, all six Config-family index key sets. See
  `file-index-secondary-runs.md`; no global guard was disabled.
- `3fb888dd1558706e40ea64cf4d425dbd9a37b784` implements the internal checked
  source/graph plan and the File publisher. The File fixture is the tracked
  compact `extensions-8327/applied.1CD.gz`; the 85 frozen 3,530,752-byte
  control is externally supplied by `IBCMD_TEST_903_FROZEN_85` with exact
  SHA-256 `be6b7623e6e806546347f9b1bd401de3ce5c92ccadda9ba7538e0326e4bb9234`.
  Current actual 8.3.27.2214: independent two ordinary module-text edits;
  8.5.1.1529: independent two blank-to-`1.0.903` Version edits, third
  peer unchanged. Actual changed/unchanged complete bundle and named CFE
  routes, active and saved main/registry/CAS/Params/schema identity,
  independent stage row/header/payload and index comparison, exact
  before-image backup, late invalid peer failure, no-op and prepared-state
  refusal all passed against isolated copies. The 85 original was verified
  unchanged by SHA-256 after every run. No registry or opaque data was seeded.

SQL uses the same checked source plan and selected manifest root/identity as
File. PostgreSQL admits the ordinary fixed catalog before locks, holds one
exclusive transaction, verifies the native `mvarchar` storage layout and
key/constraint/trigger census, and requires exact INSERT row counts and
completion tags. SQL Server captures ordinary held relations and rebinds that
complete preimage (including the native date offset) in the dedicated locked
precommit transaction before emitting parameterized rows, with exact OUTPUT
identity and full physical postimage. Both preserve retained physical bytes,
verify complete Config/CAS multipart grouping and actual lengths, recheck
source before mutation and real COMMIT, and refuse incomplete receipts.
Unknown transaction completion is explicitly not an unchanged-state claim.

Synthetic PostgreSQL wire-peer and SQL Server dedicated-precommit tests exercise
these actual transport adapters with small already-verified graphs. This is
not proof of populated real SQL extension operational parity. Previous
historical exact-build empty SQL case receipts on both profiles are in
`task7-connected-extension-stage-20261205.md`; they do not replace current
product live evidence. Current populated SQL verification needs an independently
obtained authentic ordinary settled local extension fixture, with no fabricated
registration state. Initial/structural/adopted/other asset changes, forms,
distributed scopes and activation remain explicit future work.

All current tests use the own library/CLI only. No native tool, Designer,
EDT, live application data mutation, security/instance/licence changes, vendor
adaptation or new external/internal Cargo dependency. Native index and manifest
format constants remain in their owner; the physical-adapter baseline is unchanged.

## Exact checked build and regression receipts

Code commit `7c0f1faca500b2f8d8dccf8ebb1cc7fb8b9dffe8`, tree
`424237d6fbc5da59afdaedf0e4451c2996104a80` (following evidence-only
commits cannot change the tested implementation):

| Check | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features dropin::` with exact frozen 85 control | 122 passed; no ignored, both actual File profiles |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features dropin_cli:: -- --test-threads=1` | 20 passed including actual PATH-empty own CLI File 27 save/load/import and atomic changed two-peer stage |
| `cargo test --locked -p ibcmd-filedb -p ibcmd-mssql-extensions -p ibcmd-xml -p ibcmd-schema --lib` | 43 File DB + 19 manifest + 380 XML + 137 schema passed, one pre-existing ignored XML test |
| `cargo test --locked -p ibcmd-dump --lib postgres_infobase::` | 25 passed |
| `cargo clippy --locked -p ibcmd-filedb -p ibcmd-mssql-extensions -p ibcmd-xml -p ibcmd-schema -p ibcmd-dump --all-targets -- -D warnings` | PASS |
| `cargo fmt --all -- --check`; `cargo xtask affected --base f4dc830bb2ac694c620b6b6052b8c953688429b7` | PASS; full closure requires integrated `xtask ci`, not substituted by the targeted local evidence |
| Physical-adapter guard and `-SelfTest` | PASS unchanged baseline |
| `openspec validate replace-native-configuration-operations --strict --no-interactive` | PASS |

Within the 122 root cases, actual PostgreSQL wire adapter covers 11
controls per profile (complete changed stage, empty no-op, changed OID,
wrong target layout, malformed multipart state, existing preparation,
missing INSERT completion, wrong stage postimage, retained drift, late
source refusal and uncertain COMMIT). MSSQL actual dedicated callback
covers 13 per profile (same class of controls including ordinary catalog,
column layout and changed held preimage). Every prepublication refusal has
zero durable staged rows in the peer model. These are synthetic receipts,
not a live populated SQL measurement.

The isolated submodule was intentionally not cloned. Initial affected XML
suite failed solely on a missing public fixture read; the required two
`corpus-mobile-permission-messages/native/Configuration.xml` blobs from
exact fixture pin `e059932b527bc6e7e3f33916a30c225039076588` were copied
after verifying the Git blob identities (22,035 bytes total) and the full
four-crate rerun passed. The copied fixture directory was removed
immediately; absence verified. The dump test compile similarly needed
one unchanged 1,332-byte pinned `corpus-native-right-order` fixture;
this was verified against the same pin and reused solely for the next
immediate compilation check. No fixture was committed or modified.

## Temporary-resource ledger

Every File cycle used its own `TestScratch`/CLI temporary directory; the
own test temporary root was verified empty after every completed or failed
cycle. No real SQL database was created by this increment, and the wire
peers operate only on in-memory synthetic state. Both external frozen
originals and their reference pin remain immutable. The small copied pins
(22,035 and 1,332 bytes) were removed and their exact absence verified after
the last respective test/compile use. Policy scratch was empty and removed.

The single isolated `F:/ibcmd-903-extension-bundle-import-target` belonged
only to this branch (three build jobs), was retained solely for the next
imminent regression, and was retired immediately after the last check.
Resolved exact paths, no active owned processes or reparse points; 23,052
files, 9,799,177,812 bytes before removal, `cargo clean` reported 9.1 GiB
removed. Actual absence verified for target, test and policy temporary
roots. Free bytes C/E/F before final target cleanup:
26,779,713,536 / 270,568,992,768 / 242,862,714,880; afterwards
26,778,202,112 / 270,568,955,904 / 251,905,380,352. Concurrent agents also
use these volumes; numbers are point-in-time receipts, not an estimate of
their activity. The owned worktree (105,733,051 bytes before this evidence
addition) is cleanly retired after the evidence commit; the branch and
its compact Git evidence remain for independent integration/review.
