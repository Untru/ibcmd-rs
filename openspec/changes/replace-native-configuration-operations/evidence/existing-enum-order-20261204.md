# Existing Enum order: File and shared projection (#817)

The current increment is the retained-value permutation, with the same
logical owner and value identities. It is not full Enum lifecycle or all
three-backend acceptance.

## Failing-first and positive controls

The generated `file_infobase::own_file_existing_enum_value_order_roundtrip`
initially failed during XML import: `the loaded file does not export back to
the edited tree ... Enums/CovTemplate.xml`. After selecting the complete
existing typed Enum source writer it reached apply, which still refused:
`S1: data-change: Enum.CovTemplate: ChildObjects/EnumValue: reordered`.
The corresponding log SHA-256 values are
`2c30c9e6e634b95483d9f6962b55a00089e0b1f392a8df0b22554fc15446c74b` and
`70b14aeba76cb75fc1dacf0f25a04bb4584ad219fd192559a81db59260555ec8`.

The shared projection test compares the generated old/new ordinal rows,
schema, allocations, complete Registry and XDTO with independent initial
projections on both profile layouts, with isolated and mixed descriptors.
It also proves the inverse and refuses stale Registry and XDTO groups.
These use the prior independently measured initial Enum contracts, not a
new native retained-permutation measurement.

The real File CLI control uses synthetic EnumValue UUIDs and three distinct
ordinals on both 8.3.27.2214 and 8.5.1.1529. With `PATH` empty and the platform
environment removed it creates, imports, applies, exports, permutes, applies,
exports and reverses. Exported configuration source bytes match the intended
trees except the generation-specific ConfigDumpInfo versions; its full
metadata identity census is unchanged. The actual reference bytes, ordinal
rows/indexes, Registry/XDTO, DBNames/DBNamesVersion and every unrelated
non-configuration physical table are checked. A validly stored but incorrect
ordinal is refused without changing the live file or backup. The inverse
restores the old generated rows and logical caches; repeat apply leaves
the complete File image byte-identical. Each platform's test directory is
removed before moving to the next.

## Verification

- `cargo xtask affected --base d2d993ab49fc71c9479d84f059373170eb522f04`:
  config-apply, restructure-engine and File integration suites.
- `cargo xtask check --base d2d993ab49fc71c9479d84f059373170eb522f04`:
  all six steps passed (format, workspace-crate clippy, root compile check,
  481 config-apply tests, 445 restructure-engine tests, 79 File tests;
  1,005 passed, zero failed, existing ignored tests not counted).
  Log SHA-256 `ab2c68f6ee59d7fa67f812d6695abd7d75765dc50d4a331cfed70ef81304c99e`.
- After separating a diagnostic from its preceding collection predicate to
  avoid the scanner's false-positive name-routing classification: final
  `cargo fmt --all --check`, `cargo clippy --locked -p ibcmd-restructure-engine
  --all-targets -- -D warnings`, targeted `cargo test --locked
  -p ibcmd-restructure-engine --test bootstrap
  existing_enum_reorder_matches_independent_initial_projections`, and
  `cargo test --locked -p ibcmd-rs --test integration
  file_infobase::own_file_existing_enum_value_order_roundtrip
  --no-default-features` all passed. Final test log SHA-256:
  `ae06c9d9afa38938cdf85638d2b28168732cbd734a111b5086a3dfba5119658b` and
  `3b49180d28d01dff99234e9abd965d84ae9525e344872c20f43f722d5af0829f`.
- Physical-adapter guard and self-tests passed; precisely three empty file
  census entries added, all 479 previous records and occurrence counts
  preserved in their existing order. No baseline refresh or new literal
  exemption. OpenSpec 1.6.0 strict validation passed.

## Cleanup and remaining acceptance

No native import/export/apply, SQL runtime session, new real credentials,
external application data or dependency was used. The owned temporary tree
and target are confirmed absent. `cargo clean` removed 26,162 files totalling
31.7 GiB; measured E: free space increased from 294.33 to 322.61 GiB.
The compact logs and cleanup receipt are retained, no temporary File bases,
unpacked sources or build cache. Receipt SHA-256:
`36f250850d619eb25e0f4ef5ce4ad8c815015b1109ee5c9b8c982c1c9f7af08d`.

PostgreSQL explicitly refuses the unconsumed generated relation transition;
MSSQL's S1 gate remains closed. Both require their locked typed DML and
exact recovery consumers, with live tests for both profiles. Adding/removing
referenced values, arbitrary mixed edits, independent retained-order native
evidence, full merge gate and fresh review remain required. The PR stays
draft and #817 stays open.
