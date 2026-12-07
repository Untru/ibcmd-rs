# Standalone external XML import-out — #831, 2026-12-07

## Scope and proof

Base: `a323baa6226d86af0d2756e5e6f5773c50e8595f` (the ordinary CF import-out
reviewed candidate). The new route is `ibcmd-rs infobase config import
--out=<package.epf|package.erf> <name.xml>`; it does not open the File or SQL
context or require a platform process. The selected root XML and the exact
same-stem companion directory, if any, comprise the complete input. Unrelated
sibling packages and Git administration are not part of that source. Case-aliased
selected paths, links, invalid source kinds, incompatible dialects, unknown
sidecars and output/report/context overlaps are refused. CFE is not admitted.

The existing external compiler runs on a checked private copy. The packed
archive is independently reopened, external identity and complete service
envelope/inventory checked, then decoded through the existing external reader.
Every stored entry is accounted for, and the complete output source path set
and every file are compared with the sealed input, not merely the row's primary
reported output. Exact bytes are preferred; the already strict source content
comparator is used only for admissible formatting differences. Original input
and report reservation are rechecked immediately before exclusive publication
of the verified bytes by an owned hard-link commit. The output parent must
exist. Prior output is never overwritten on repeat. A late supplemental report
failure does not remove an already committed package.

## RED/GREEN

The new four-cell integration test was RED on unchanged base production:
`config_import_out_builds_selected_external_packages_on_both_profiles` exited
1 with `ordinary CF import requires a complete Configuration.xml source`.
Base CLI SHA-256:
`76093E862E15AD9B1F8919DF9FB9708F5278DDE4E7C643CBCEAA074C90CB1C19`.

Candidate build: Rust 1.95.0, `cargo test --locked --offline --profile iter -p
ibcmd-rs --lib --test integration --no-default-features --no-run`.
CLI version 0.9.0, SHA-256
`8014FBB94A78983DB07FE30B5F4451E93308B28E7C279571CA80D270A8577263`;
unit test binary `F79D9A26544AC046F2BD34CFD46AFA407402BB2EB8AAAA333D2412C2320461B9`,
integration binary `7762100FC423D77074601265F1F1AE269F3606F626F5651D30C04DE9F4A7DF61`.
All test processes ran with empty `PATH`; no native process or DB was used.

| Test selector | Result |
|---|---:|
| `dropin::external_package::tests` | 2/2 (alias refusal, precommit refusal and no-clobber) |
| `dropin::import_out::tests` | 1/1 (ordinary CF report commit boundary) |
| `dropin::extension_first_install::tests` | 7/7 (shared SourceTree regression) |
| `dropin_cli::` | 31/31, including 4 rich/minimal external package cells and external refusal cases |
| `cf_bootstrap_external::dropin_combined_external_packages_preserve_frozen_native_source` | 1/1, 4 independent complete native source cells |
| `cf_bootstrap_external::a_processor_builds_from_its_tree_alone` | 1/1 |
| `cf_bootstrap_external::a_report_builds_from_its_tree_alone` | 1/1 |

The rich 2.20 public fixtures exercise, among other assets, form/module,
template and report DCS sources. The 2.21 tests use the existing public seeds.
Both select `8.3.27.2214` / `8.5.1.1529` explicitly, read back through own
`cf export`, and assert the full source inventory, exact file bytes, unchanged
selected source and unrelated siblings, absent data context and unchanged
existing package on repeat. Negative inputs leave no package; the unit tests
also exercise the publication refusal boundary directly.

Independent public combined source oracle:
[previous external build measurement](../../build-xml-221-external-packages/evidence/combined-external.md),
with the pinned `1c-fixtures` coverage submodule. The test verifies the input
hash and exact inventory, compiles through the *new* CLI, exports through own
`cf export --platform <profile>` and compares every path and byte, including
rechecking the original input. All four combined trees consist of a single
`CovCombined.xml`.

| Candidate profile / kind | Retained native source profile | Bytes | Native XML SHA-256 | Result |
|---|---|---:|---|---|
| 8.3.27.2214 EPF | 8.3.27.2342 | 108761 | `49e65f401735560d93218aa70fc899076784d15c9ab239f1c186a77b1113724f` | byte-exact |
| 8.3.27.2214 ERF | 8.3.27.2342 | 108901 | `c2129b4035be8e1c620b1742f480b3a30927ca71a0d0997eaa5002cfe2b601ed` | byte-exact |
| 8.5.1.1529 EPF | 8.5.1.1150 | 108816 | `c96bfa14caa94c86945594bd2b5faa4e909cb7b46e0b062d3eafe9d453ef8ca9` | byte-exact |
| 8.5.1.1529 ERF | 8.5.1.1150 | 108984 | `435c461478bc43b7f6537578f94878978a9df9d323ac5452f05256df18d4af56` | byte-exact |

The historical native measurement separately confirmed that native 1529
exported the earlier built 8.5 packages to those exact 1150 XML bytes. The
present run is not a native execution, exact-build native import/write test,
or byte parity claim for the packed container; it is a complete standalone
source round-trip on the named CLI profiles against immutable native source.
No other profile is inferred from this witness. Targeted suites do not replace
the repository's full required CI or independent review.

Local gates: `cargo fmt --all --check`, physical-adapter policy guard and its
`-SelfTest`, OpenSpec 1.6.0 `validate replace-native-configuration-operations
--strict --no-interactive`, and staged `git diff --check` all passed.

## Deferred external export-file route

Do not admit it via the legacy per-row projection. `external::export::finish`
moves the pseudo-object folder, removes `ConfigDumpInfo.xml`, rewrites the
root to external XML and renames references in companion files. Its
`rewrite_report` explicitly clears `source_receipt`. More importantly,
`export_packed_entries_to_source` calls the receipt path with
`verified_cf=None`; in `ibcmd-dump`, `capture_source_receipt` is enabled only
for a verified ordinary CF or an active held extension. There is no complete
original external writer ledger to remap. A reported module alone does not
prove that its form XML or secondary assets were written. The missing proof
requires a distinct typed external receipt, full metadata/asset audit,
validated service classifications and complete one-to-one transformed path
and content verification.

The measured native grammar writes `<stem>.xml` beside the optional
`<stem>/` companion, not inside a newly created single output directory.
Existing atomic directory publication does not commit both sibling names as
one operation with a no-clobber guarantee. There is no retained evidence of
an alternative atomic parent grammar. Both problems must be resolved before
admitting `config export --file=<.epf/.erf>`; existing own `cf export` remains
available. The import route above has an independent sealed source oracle
and does not rely on the incomplete projected report for its source proof.

## Resource ledger

Unique owned scratch `F:\ibcmd-831-external-tmp-20261207`, worktree
`F:\ibcmd-831-external-packages-20261207`, iter build target
`F:\ibcmd-831-external-target-20261207`. No DB or SQL connection. All disposable
test trees and packages were removed by guards. RED, preliminary tests and
each of the seven final selectors had zero scratch entries after completion.
One transient build-process entry during the first overlapping unit check
was gone when the build finished; the unit checks were rerun with zero entries.
The independent public fixture root was read only and no corpus was copied.

Final selector cycle free bytes (parallel agents also use these drives):

| Selector | C before → after | E before → after | F before → after |
|---|---:|---:|---:|
| external units | 32580493312 → 32580493312 | 270519234560 → 270519234560 | 254826283008 → 254824796160 |
| ordinary report | 32580493312 → 32580558848 | 270519234560 → 270519234560 | 254824538112 → 254817554432 |
| extension units | 32580558848 → 32580411392 | 270519234560 → 270519234560 | 254817554432 → 254742978560 |
| drop-in CLI | 32580411392 → 32579428352 | 270519234560 → 270519234560 | 254742978560 → 254466609152 |
| combined source | 32579428352 → 32579465216 | 270519234560 → 270519234560 | 254466609152 → 254451695616 |
| legacy EPF | 32579465216 → 32579399680 | 270519234560 → 270519234560 | 254451695616 → 254451265536 |
| legacy ERF | 32579399680 → 32579424256 | 270519234560 → 270519234560 | 254451265536 → 254447026176 |
| fmt, policy, strict OpenSpec | 32581537792 → 32531062784 | 270519234560 → 270518464512 | 254350872576 → 253116682240 |
