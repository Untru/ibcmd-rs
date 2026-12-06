# Existing Enum value addition (#817)

Source commit `b2e6cc1593f8b1b8d567d052748e33d09151687a`, fixture submodule
`0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`. The clean test binary reports
ibcmd-rs 0.9.0, the exact source commit and `dirty=false`. Binary SHA-256
`0042ff4d2e31041295277d250d6c01de3c0d8647aedd0f48369eef6c7e406691`.

## Failing first and local verification

The independent-initial-projection test first failed against the retained
permutation-only planner: `Enum permutation changes value membership or
metadata`. Red log SHA-256
`6fbe8ae6853b3b9e064ec7b6817379bb7f71a5fc83f76ef072381c81b21057e8`.
The new planner proves addition between retained values with simultaneous
reordering, first value in an empty owner, aliased identity refusal and
ordinary deletion refusal, with isolated and mixed descriptor inventories
on both profiles. Registry/XDTO and typed rows are compared to independently
constructed initial projections; schema and DBNames remain identical.

- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap enumerations::`:
  12 passed, including both profiles and both inventory shapes. SHA-256
  `862260269c445652a765c1b01ea7f79192237595b48205525c338781016c203a`.
- `cargo test --locked -p ibcmd-rs --test integration
  file_infobase::own_file_existing_enum_value_order_roundtrip --no-default-features`:
  both profiles, source roundtrip, exact generated reference/ordinal keys and
  indexes, Registry/XDTO/DBNames/unrelated relations, byte-exact previous
  generation backup inspected in a fresh disposable file DB, and no-op repeat.
  SHA-256 `be2e49c3c6287c75201ea15ef9f21c1261677d98bbe58c62896c513bf2f8e8e1`.
- `cargo xtask check --base e17bc9929`: all six steps passed (format,
  workspace-crates clippy, root compile check, 482 config-apply tests,
  446 restructure-engine tests, 79 File integration tests; 1,007 tests).
  SHA-256 `214d4e3a2ca2bd6cbc176a3db3ef6874657f8dba1103072a144965f9528470b3`.
- Final SQL recovery digest refinement: `cargo clippy --locked -p
  ibcmd-config-apply --all-targets -- -D warnings` and targeted test
  `digest_binds_nulls_complete_census_and_variant_type` passed (1 additional
  test). Test log SHA-256
  `c26e784b8e2709f01c009e4fe0a68ad777d7597bc24bff20d8eb1ce0b0ebad36`.
  Physical-adapter policy guard and self-tests passed; precisely one new
  empty file census entry, no new literal exemption. OpenSpec strict passed.

## Live SQL verification

Both `tools/own-enum-order-sql.py` and `tools/own-enum-order-mssql.py` ran
with `--addition --execute --confirm-owned-targets` against the clean sealed
binary. Each tests the same authored three-to-four value transition, exact
canonical source and ConfigDumpInfo identity census, unchanged DBNames and
unrelated tables, exact affected cache changes, stored ordinal drift refusal,
exact recovery, reapplication and repeat no-op. A clean-room separate table
receives a reference to the added value after apply: recovery must refuse and
leave the entire database unchanged. Removing that control reference permits
exact recovery again. SQL Server returned `Enum membership recovery
application data changed` on both profiles. PostgreSQL also rejected an
attempted recovery-artifact format downgrade. No native calls.

| Backend | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| File | pass | pass |
| PostgreSQL | pass | pass |
| MSSQL | pass | pass |

PostgreSQL complete run manifest SHA-256
`5f599fdcd0da3a0de59e07b1d47f0ec650c2786b0b98e5817976423528dcfb21`.
Profile receipts respectively
`4087e04bd8cc6aa7762f1e0e6c8a439a0802ba0b89bf46f2eb012f78b615579d`,
`6035445d855163590b2409ff31326857b08f528c45abde0b314b6f5edc8fd1ed`.
MSSQL complete run manifest SHA-256
`bf67d9d1a03f14ba0870802c7ad98a60593ab1f41b02e5ff2c6a6ff3a9adeacf`.
Profile receipts respectively
`02f3bbf0ee4f0c5ca00d938b62f3fd3ca66f6cf4dc854b29fe84b26e38d6528b`,
`b9b0763073f1c201eaab1016ced900d39d76029c0bdb8131053f868b99e8c6e2`.

## Cleanup and remaining scope

All four SQL databases dropped and verified absent; each case removed its
source/export/recovery trees before the next case. Combined SQL scratch
removed: 26,006,533 bytes, plus the disposable database storage. Only the
compact case logs and manifests remain (215,801 bytes in total). File test
databases and recovered copies were removed, then the empty scratch folder
and unique owned build target were removed. `cargo clean`: 29,863 files,
37.4 GiB logical; 36,617,531,392 bytes of actual free E: space recovered.
Cleanup receipt SHA-256
`4211930fc3ba1e73d703a3593d256dccb1a7f9e300cfd6e456a7242d0685431e`.

Ordinary metadata-directed deletion and migration of retained references,
arbitrary qualified mixed structural edits, independent native same-stage
membership parity, full merge gate, and fresh review remain open. No claim
of full Enum lifecycle or completion of #817.
