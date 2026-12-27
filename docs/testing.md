# Test suites

The repository has explicit portable, research-corpus, and live MSSQL test
boundaries. CI selects them through Cargo packages and features; it does not
maintain a list of tests to skip.

## Merge gate

Nothing in the gate needs SQL Server, a 1C installation, a platform
executable or a local research corpus: the tests read `tests/fixtures` and
build what else they need in the system temporary directory. Before merge,
`Offline E2E` requires OpenSpec (strict), Quality and the focused
`Offline matrix (Windows)` round trip. No Linux round-trip or release build
runs as part of this PR gate. Full-matrix test builds keep line tables only
(`CARGO_PROFILE_DEV_DEBUG=line-tables-only`). The focused runner omits debug
information for workspace packages only and keeps debug assertions and
overflow checks enabled. It uses the COFF linker from the pinned Rust
toolchain and optimized hashing and compression dependencies.

On pushes to master and manual runs, the full offline matrix uses Linux
x86-64 and ARM64, Windows and macOS ARM64. Its test commands include:

```text
cargo clippy --locked --workspace --exclude ibcmd-rs --all-targets -- -D warnings   # Windows; Quality on Linux
cargo test --locked --workspace --exclude ibcmd-rs
cargo test --locked -p ibcmd-rs --test '*' --no-default-features
cargo test --locked -p ibcmd-rs --lib --no-default-features
```

`cargo xtask ci` runs the full local checks; `cargo xtask pr-ci` runs the
focused comparison locally. The full hosted matrix also checks native
micro-corpus parity and audits each release-shaped binary (including
GLIBC on Linux, SBOM, the release boundary and packaging). Its Windows
lane validates the corpus with both PowerShell editions. Only master
writes the shared matrix Cargo caches. A parallel `Focused cache seed
(Windows)` job on pushes to master builds and verifies the focused profile
and saves its separate cache; PRs may restore it but never save it. For a
controlled benchmark, add the `ci:cold-cache` label before opening the PR
or pushing its next commit. The required Windows job is unchanged, and an
additional Windows cold-cache job runs the same target with fresh Cargo
registry, build and compiler-cache directories and no cache restoration or
save. Remove the label before ordinary follow-up pushes. The focused Windows
job uses checksum-pinned sccache 0.20.1 as the Rust compiler wrapper only in
CI; the local cache is read-only on normal PRs and saved only by a successful
master push. After reporting the cold result, the opt-in job cleans every
local package from its isolated target directory and rebuilds/tests with the
dependency artifacts and its disposable compiler cache retained. It requires
compiler cache hits and identical reports, and records this same-runner warm
replay separately, not as the duration of the cold check. Compare runner-start duration,
dependency fetch, pinned fixture checkout, compilation and comparison;
record queue time separately.

`cargo xtask affected` prints focused test commands for changed packages and
root integration suites. For workspace package changes it also asks Cargo
for reverse dependencies, including all features and targets. When the root
is a direct or transitive consumer, it recommends covering root unit tests,
integration suites and `cargo xtask ci`; `cargo xtask check` prints the same
guidance without automatically running the unfiltered root unit harness.
The graph lookup is locked and offline. If it fails (for example, an
all-target dependency is absent from the local cache), it reports the error
and conservatively recommends root checks rather than claiming no consumers.

The task runner has its own dependency-free workspace. Run its regression
tests with `cargo test --locked --manifest-path xtask/Cargo.toml`.

Both the focused Windows PR lane and the full Windows matrix run the
portable strict SQL trace tests without a database. The focused job overlaps
the same trace suite with fixture preparation and Rust compilation, waits
for all three to complete successfully, and uploads its trace log. The full local gate
runs the same portable tests on Windows.

The research probes and the live MSSQL tests below are behind features and
not part of the gate. On master and manual runs,
`.github/workflows/ci.yml` also compiles the root package with
`platform-oracle` on Windows:

```text
cargo check --locked -p ibcmd-rs --all-targets --features platform-oracle
cargo test --locked -p ibcmd-rs --no-run --features platform-oracle
```

## Root integration suites

`tests/integration.rs` builds the root package's integration suites as
modules of one test binary, so the large root library is linked once rather
than once per suite. A test there is named `<suite>::<test>`:

```text
cargo test --locked -p ibcmd-rs --test '*' --no-default-features            # every root suite
cargo test --locked -p ibcmd-rs --test integration cf_export:: --no-default-features
cargo test --locked -p ibcmd-rs --test integration cf_export::clean_room_cf_exports_known_families_with_an_empty_path -- --exact
```

The suites of that binary run in parallel in one process, so none of them may
change process-wide state, and scratch directories need names of their own
(`common::temp_dir` refuses a tag that two suites use). The filter
`<suite>::` matches test names by substring, so it also runs a suite whose
name ends with `<suite>` (`extension_export::` runs `file_extension_export`
too). A suite that runs process-global engine operations in the test
process (cancellation scopes, offline rows, the offline compile,
stored-object views) or needs its own `main` keeps a `[[test]]` target of
its own in `Cargo.toml` and runs with `--test <suite>`. The manifest sets `autotests = false`; the test
`every_suite_file_is_built` fails when a `tests/<suite>.rs` file is built by
no target or by two.

## Temporary directories

A test removes every directory and file it creates under the system temporary
directory, on success and on failure: it holds the path in a guard whose
`Drop` removes it. A `remove_dir_all` at the end of a test does not count,
since a failing assertion skips it. The guards are `common::Scratch`
(`common::temp_dir`, `common::temp_file`) in `tests/`,
`test_scratch::TestScratch` in the root library, and `tempfile::TempDir` or a
guard of the crate's own in `crates/`. Names are unique per run (a UUID, or the
process id with a counter or a timestamp), so the runs of two worktrees on one
machine share no directory but the two kept corpora below.

`IBCMD_TEST_KEEP_FIXTURES=1` keeps the fixtures for debugging; no other value
does, and no gate sets it for the Rust tests.

A run leaves three names on purpose. Two are the editor-server corpora that
the VS Code tests read by name: `ibcmd-external-editor-server-protocol`
(`IBCMD_TEST_ROWS`, `editors/vscode/README.md`) and
`ibcmd-external-editor-server-export`. The third is the empty `ibcmd-rs`,
the parent that the engine's own scratch folders share.

The offline matrix runs its tests with `TEMP`, `TMP` and `TMPDIR` set to an
empty directory and fails when anything else is left there. On Windows the
offline and release workflows verify that the temporary directory is on a
local fixed NTFS volume. If `RUNNER_TEMP` is on ReFS, the selector uses a
verified Windows temporary directory instead. The test inputs move, not the
build target directory, and the file-infobase snapshot checks remain enabled.
`cargo xtask ci`
does the same: its cargo test steps get a directory of their own,
`ibcmd-ci-<hash of the worktree path>` in the system temporary directory
(a Unix socket path the tests bind must stay short), which it checks
afterwards and then removes.

## Focused pull-request gate

`cargo xtask pr-ci` runs the dedicated `coverage_round_trip` target with
default features disabled. Initialize the pinned public fixtures first:
`git submodule update --init --recursive`. The test uses the existing
combined configuration, CFE, EPF and ERF corpus, the prescribed CF fallback
sets, and disposable file infobases. It never invokes installed 1C or live
SQL. It compares the native XML variant by variant, excluding
`ConfigDumpInfo.xml` as in the corpus protocol.

The same target still runs under `--test '*'` in full master and release
verification. The Windows PR job publishes its build/test durations, the JSON verdict,
and logs even when a regression is found. The verdict distinguishes exact
known gaps, resolved entries, and new/changed failures. Locally, set
`IBCMD_ROUND_TRIP_REPORT` to a new file in an existing directory to keep
the same JSON; the test never updates the reviewed baseline.

## Research corpus suite

Tests behind `research-corpus-tests` are opt-in manual probes. Most depend on
artifacts outside the portable repository test data. The current external
inputs include:

- source-tree scans that read `lab/ssl_*`, `lab/sfc`, or `D:\УХА\sfc`;
- module-blob probes that read the same lab/SFC trees or `E:\ibcmd_lab`;
- MOXEL comparisons and diagnostics that read `lab/ut_ibcmd_*`,
  `E:\ibcmd_lab`, or `.tmp_selected_dp_outdir.txt` (a local, untracked file
  holding the path of a selected export; `.tmp*` is ignored by Git);
- the external Avansovy round-trip diagnostic in `source_audit`.

Three pre-existing, ignored `module_blob` spreadsheet-packing diagnostics use
inline data rather than an external corpus. They live in the same opt-in manual
runner so the `--ignored` selector below selects one coherent lane and nothing
from the default legacy suite.

The similarly named `scans_real_register_family_layouts`,
`scans_real_chart_of_accounts_layouts`, and
`scans_real_chart_of_calculation_family_layouts` tests build synthetic trees in
the system temporary directory. They are portable and remain in the ordinary
root test harness.

Five MOXEL baseline tests use raw inputs committed under `tests/fixtures`, but
their expected `Template.xml` baselines are loaded from an external
`lab/ut_ibcmd_*` tree. Those tests therefore remain research-corpus tests; a
committed raw input alone does not make the comparison self-contained.

All research-corpus tests are both feature-gated and ignored. On a workstation
where every referenced corpus and marker file is provisioned, run only that
class with:

```text
cargo test --locked -p ibcmd-rs --features research-corpus-tests --lib -- --ignored --nocapture
cargo test --locked -p ibcmd-dump --features research-corpus-tests --lib -- --ignored --nocapture
```

The exporter's own probes live in `ibcmd-dump`; the root's feature forwards
to the crate's, and the root keeps the ones that read root code.

The `--ignored` selector is intentional: enabling the feature alone must not
also run the 179 known legacy failures. Some diagnostics still return early
when an optional corpus root is absent, so the research runner is responsible
for validating its prerequisites. Windows-looking paths used only as parser
input or expected values do not access the filesystem and remain ordinary unit
test data.

## PictureDecoration export regression (#1453)

Use the four synthetic files from [issue #1453](https://github.com/Untru/ibcmd-rs/issues/1453)
in a separate directory. Pass the built CLI and that directory to the test.
The samples are independent of the pinned coverage submodule. This check is
run explicitly and needs no installed platform.

```text
python3 tests/scripts/picture_decoration_export_test.py target/debug/ibcmd-rs /path/to/samples
```

The test checks the four input hashes before using each file, exports
baseline and revision 2 CF and CFE to fresh directories, and checks every
picture reference, item path, PNG length and SHA-256 against the documented
Designer export. A successful process exit alone cannot establish that the
images were written.

## MSSQL live suite

`mssql-live-tests` contains tests that invoke `sqlcmd` against local SQL Server
databases and compare their blobs with a provisioned research source tree. They
remain ignored even when compiled so that enabling a feature cannot contact a
database accidentally.

Prerequisites currently include integrated access to `localhost`, databases
`ut_ibcmd` and `ut_ibcmd_sweep_01`, `sqlcmd` on `PATH`, and matching
`E:\ibcmd_lab` sources. Run only the live comparisons explicitly:

```text
cargo test --locked -p ibcmd-rs --features mssql-live-tests live_compares_native_and_packed -- --ignored --nocapture
```

Neither opt-in feature is enabled by default or in ordinary CI.

The built-in SQL client's nine live tests live in `ibcmd-sql`. They retain
their `sql::mssql::live_tests::` names and are run explicitly against the
disposable `tempdb` tables described in that module:

```text
cargo test --locked -p ibcmd-sql --features mssql-live-tests sql::mssql::live_tests:: -- --nocapture
```

The root's `mssql-live-tests` feature forwards to the crate and to
`ibcmd-dump`, whose ignored live test of the storage generation overlay reads
a lab database named by `IBCMD_RS_DYNGEN_DB`; the ignored root blob
comparisons above remain in `ibcmd-rs`.

## Public Coverage corpus

Coverage native inputs, combined configurations and fixture records are pinned
as `tests/fixtures/1c-fixtures` from https://github.com/Untru/1c-fixtures.
Clone with `git clone --recurse-submodules` or run
`git submodule update --init --recursive` after checkout/branch changes.
CI initializes the exact gitlink; it never follows a moving remote branch.

`python tools/coverage/fixture_paths.py` rejects an absent/dirty/wrong checkout,
changed/missing/extra fixture bytes and orphaned local baseline references.
`cargo xtask ci` runs it plus native generator tests from the pinned corpus.
Converter equality baselines remain under `tests/fixtures/coverage`; source-probe
diagnostics remain in `tests/fixtures/coverage-records/source-probe-expectations.json`.
`tests/coverage_round_trip.rs` writes the native XML of the corpus's
all-in-one sets back with ibcmd-rs (`cf bootstrap`, and an import into the
empty file infobase of `tests/fixtures/file-infobase`) and compares the
export with it; its known gaps, each with its issue, are in
`tests/fixtures/coverage/round-trip.json`. The test-suite audit behind it is
`docs/test-audit.md`.
Update the public corpus first, then its gitlink and converter code in a PR.
Changing the corpus does not authorize removing an existing passing expectation.

### Five-property pilot (#1437, #1468)

Use an isolated checkout of the pinned fixtures. Verify the release archive
and executable first, or build `cargo build --locked --profile iter` from a
known revision and record the executable SHA-256. With Python 3.10+ run

```text
python3 -B -m unittest discover -s tools/coverage -p test_property_pilot.py
python3 -B tools/coverage/property_pilot.py <ibcmd-rs> <new-report.json> --sha256 <executable-sha256>
```

All conversions use `ibcmd-rs --telemetry`. To replay one build add
`--build 8.3.27.2214`, `--build 8.5.1.1150` or `--build 8.5.1.1529`.
Each profile includes 90 cases and six additional empty-element probes
(`reset_probes`). The latter test explicit empty input without assuming
it means a reset. Select cases by operation, field, Server context,
old and new value, and `short`. A null new value removes the tag.
Add `--catalog-presence` for the separate #1475 matrix (109 extra
cases per build). Each update starts with either of two explicit values.
The selected import passes the actual Catalog path. A zero code length
uses the description-only variant for both the original and the edit.
`database_created` records whether a refused File creation left a database
file. The File integration test checks CONFIG and CONFIGSAVE separately.

Tree digests cover the sorted mapping of relative paths to file SHA-256
values, excluding only ConfigDumpInfo.xml. The report hashes this file
separately when present. An additional saved-CF control omits it from
the copied input to isolate its effect on no-op detection.

Totals list exact trees, changed trees and refusals, in order. Even
`no_changes` counts as a refusal when the CLI returns nonzero. Its
unchanged controls also require a matching re-export of the base CF.
The pilot totals are historical observations. Independent checks use
the saved CF and corresponding native top-level catalog and common
module XML. They cannot establish how the platform treats an edited
input. Each such row identifies its missing operation-specific reference.

#### Check explicit values through EDT

From the same pinned checkout, use the verified release executable and a fresh report path.

```sh
python3 -B -m unittest discover -s tools/coverage -p 'test_property_edt.py'
python3 -B tools/coverage/property_edt.py <ibcmd-rs> <new-report.json> --sha256 <executable-sha256>
```

This separate regression test reuses 11 complete inputs per build. It converts
XML to EDT, copies the project without `.ibcmd-provenance`, then converts the
clean copy back to XML. The profiles are `edt-2025.2-xml-2.20` for 8.3.27.2214
and `edt-2025.2.3-xml-2.21` for both 8.5.1 builds. The report checks the names,
UUIDs and six values in the two MDO files, including the Server context.
A null value in the EDT column records an absent tag. The XML trees must have
the same digest under the pilot rules above. All 33 cases must pass.

These are checks on ordinary objects in the converter. The results do not
establish the platform defaults for omitted XML, extension inheritance or
database updates. They stay outside the P0 counts below.

#### Check the explicit P0 controls

Run the pilot with all three profiles and a new report path:

```sh
python3 -B tools/coverage/property_pilot.py <ibcmd-rs> <new-report.json> --sha256 <executable-sha256> --require-p0
```

The full check compares the measured case identities with the recipe. It
counts exact readbacks for 48 catalog updates, 24 common-module updates,
33 complete CF creations, 33 complete File creations and 3 comment-only
updates. The last three are extra small-CF cases under `comment_control`,
outside the historical 90 rows per profile. The saved-CF check compares
256 catalog and common-module XML files with the pinned native trees.

For each exact explicit saved-CF edit the strict check also changes the
single property back on the new export. It uses the **edited CF** as the
second base. The returned tree must match the original export, excluding
the service file `ConfigDumpInfo.xml`. The 15 reverse steps are reported
in `p0.saved_cf_reversals`, separately from the 141 forward controls.
Each forward row carries the result in `reverse` when attempted.

Inspect `p0.passed`, `p0.counts`, `p0.targets` and `p0.failures`. The check
returns 1 after saving completed measurements if an explicit control differs
or is refused in either direction. An incomplete case inventory also returns 1 and records the
reason instead of publishing partial counts. An invalid build filter,
untrusted executable, mismatched native XML or failed safety check can abort
before a report is created. Do not combine `--require-p0` with `--build`.

An exact requested edit checks the resulting tree against the supplied
input. It does not establish the platform's handling of missing tags or
empty values. File update readbacks measure the imported configuration.
Database apply, SQL and extension acceptance require separate evidence.

### Saved property map (#1472)

[Property-map replay and control boundaries](property-map.md) covers the
three pinned combined configurations, inherited slots, explicit zeros,
saved-CF edits and omissions, and the separate five-property pilot totals.
