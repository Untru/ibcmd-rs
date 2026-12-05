# Existing Enum order: PostgreSQL publication and recovery (#817)

This continues the [shared/File permutation](existing-enum-order-20261204.md)
increment. The PostgreSQL adapter now consumes the same generated-row plan;
MSSQL and the remaining full lifecycle acceptance are not claimed.

## Failing-first real database

`tools/own-enum-order-sql.py` uses a three-value synthetic Enum from the
public Coverage templates, the verified custody helpers, a sealed own
executable and an empty platform environment. It refuses to touch any
database except the uniquely created lab target. At commit
`62868019855b0f96de38b6fe11f608d437f00fe2`, initial create/import/apply and
retained source staging succeeded on 8.3.27.2214; ordinary apply failed with
`PostgreSQL Enum order requires its separate locked ordinal-row execution and recovery plan`.
The complete catalog and all table rows remained unchanged. The failed
database and 1,299,231 bytes of scratch were removed and absence verified.
Red receipt index SHA-256:
`12e4195c5a6bbe39bfb1a685856f639a499f68b1d7392fe2f5b7917ff03499b7`.

## Live acceptance on both exact profiles

Sealed executable commit `15b9567e32bae024d0494286b417bd507d3e9f86`, SHA-256
`20a9e09af543271e9f7c6bfd7b8ec420502d0494bf667cded3ce4c6c18f85a10`.
Fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`;
runner SHA-256
`4847c8883d0741059db511107217ee31d0774a8e792a152e1b2c1415cd3308b0`.
Reproduce with `python tools/own-enum-order-sql.py --binary <sealed own binary>
--binary-sha256 <hash> --commit <full commit> --execute --confirm-owned-targets`.
Default without `--execute` is dry-run. Both profiles passed:

| Profile | Receipt SHA-256 | Removed scratch bytes |
|---|---|---:|
| 8.3.27.2214 | `ba412e680b918fd18b63403c88bb5c1a4e1ca0b71566ae3d388ad0ee637391ab` | 7,980,091 |
| 8.5.1.1529 | `5023b2e9fad698ef6e4d236ecf7fa6bf693263cee95505afa9eab48d209c0854` | 7,985,434 |

Complete green index SHA-256:
`7473e169e23fc37fbbe752ef3ede5e374efca23ba16ea462a2171b2fbe2450d0`.
For each real PostgreSQL database:

- The original three physical reference/ordinal pairs match the synthetic
  UUIDs in their original order; only the staged configuration changed in
  the retained import.
- Ordinary apply atomically changes precisely the expected generated Enum
  relation, Registry, XDTO and the normal configuration/cache epoch. Full
  table/index catalog equality, all unrelated rows (including a populated
  independent control table) and unchanged DBNames are verified. Source
  bytes and ConfigDumpInfo identities match the intended permutation.
- A changed generated postimage is refused by recovery (`PostgreSQL initial
  record changed in _Enum53`). A copied artifact with the Enum proof removed
  and its format downgraded is refused (`recovery physical table inventory
  differs`). Both failures preserve the complete current database.
- Genuine recovery restores the exact complete pre-publication snapshot,
  including the saved pending stage, old generated ordinal rows, caches,
  all table data and the physical catalog. A wrong active ordinal is then
  refused before creation of a new artifact or any publication write.
- Reapply succeeds; repeat is a complete data/catalog no-op. Importing and
  applying the inverse source restores every original generated row, all
  nonservice data, source bytes/identities, DBNames and both logical caches.

All three created disposable databases were dropped with verified absence;
temporary source trees, recovery packs, runtime data and snapshot copies
were removed. Only compact receipts, command logs and hashes remain. No
native configuration executable or private configuration was used.

## Local gates

`cargo xtask check --base 54d8345284bfa83bf9df93f2a70d53099ee35891`:
five steps passed, including formatting, workspace-crate Clippy, root
compile check, 481 config-apply and 445 restructure-engine tests (926 passed,
0 failed; already ignored tests excluded). Strict OpenSpec 1.6 validation
and the physical-adapter policy guard passed. Only the new PostgreSQL
adapter file's empty policy record was added; all 482 prior records and
their counts remained unchanged. The full draft-to-merge CI gate is still
required.

`cargo test --locked -p ibcmd-rs --test integration --no-default-features --
file_infobase::own_file_existing_enum_value_order_roundtrip
postgres_config_recover_cli::` passed all three selected tests (0 failed).
Check and root-regression log SHA-256 respectively:
`7f6349f138c83b65fdfd7796ebda1fcc4999199ab0248da1e7c06bcada9eaa6e`,
`987e60b13b503dc11aabc789734c714648ca1063fdf53e13b43035be2d70bfd2`.

At cycle end the owned build target and temporary directory were confirmed
absent. `cargo clean` removed 37,681 files, 33.5 GiB total; actual free E:
space increased from 291.158 to 322.605 GiB. Cleanup receipt SHA-256:
`d1773b1d49d382226643913e0f84cfde219d78825c4e232ff952a735ea115442`.

This is real own storage/runtime-independent publication evidence, not a
new independent native same-stage or running-platform session observation.
Full SQL Server acceptance, value addition/deletion/reference migration,
the wider family matrix and final merge gate/review remain open.
