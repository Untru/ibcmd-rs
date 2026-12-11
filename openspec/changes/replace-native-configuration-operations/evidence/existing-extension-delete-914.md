# Existing Extension Deletion Evidence (`#914`)

## Scope

Own verified `infobase config extension delete --name=<name>` without invoking
native 1C platform tools, across File (`.1CD`), PostgreSQL, and SQL Server,
for ordinary local extensions without extension-owned database tables or
scheduled-job service groups.

## Measured Native Physical Contract (`8.3.27.2214` and `8.5.1.1529`)

Before/after table comparisons on disposable clean-room databases confirmed that
deleting an ordinary local extension removes strictly:

1. The selected extension's row in `_ExtensionsInfo` (leaving all peer extension
   rows, including `_ExtOrder` and `_Version`, byte-identical).
2. Any staged rows prefixed with `<physical_id_uuid>__` in `ConfigCASSave`.

Active `ConfigCAS` entries (including digests shared with peers), `Config`,
`ConfigSave`, `DBSchema`, `SchemaStorage`, `Params`, and `Files` remain
untouched.

## Live Clean-Room Verification (Windows)

All tests ran against clean-room synthetic extensions (`ТестРасширение` from
`tests/fixtures/external/test_extension/input.cfe` plus an active peer
`ExtBeta`), with `ТестРасширение` also restaged into `ConfigCASSave` before
deletion, and all disposable databases removed immediately afterward:

| Backend & Platform | `ibcmd-rs` Delete Outcome | `ConfigCASSave` | `ConfigCAS` | Native Peer Verification (`extension list`, `extension info`, `config export`) | Repeat Delete |
|---|---|---|---|---|---|
| File `8.3.27.2214` (`applied.1CD.gz`, `mixed.1CD.gz`) | `exit 0`, native Russian `[INFO]` lines | selected rows removed (`mixed`) | unchanged | offline `dropin_cli` E2E verifies remaining peer + `.ibcmd-rs.bak` backup | `exit 1`, native `не найдено` |
| File `8.5.1.1529` (live disposable `.1CD`) | `exit 0`, native Russian `[INFO]` lines | selected rows removed | unchanged | native `ibcmd 8.5.1.1529` confirms `ExtBeta` byte-identical & exports cleanly | `exit 1`, native `не найдено` |
| MSSQL `8.3.27.2214` (live disposable `localhost` DB) | `exit 0`, native Russian `[INFO]` lines | `5 -> 0` | `11 -> 11` | native `ibcmd 8.3.27.2214` confirms `ExtBeta` byte-identical & exports cleanly | `exit 1`, native `не найдено` |
| MSSQL `8.5.1.1529` (live disposable `localhost` DB) | `exit 0`, native Russian `[INFO]` lines | `5 -> 0` | `11 -> 11` | native `ibcmd 8.5.1.1529` confirms `ExtBeta` byte-identical & exports cleanly | `exit 1`, native `не найдено` |

## Synthetic SQL & Unit Verification

- `dropin::extension_delete::sql::tests::mssql_delete_removes_selected_row_and_stage_preserving_peer_and_shared_cas`:
  proves held-transaction SQL deletion on both `80327` (`2.20`) and `80501` (`2.21`)
  profiles removes only the selected `_ExtensionsInfo` row and `<prefix>__*`
  stage rows while keeping peer rows, peer stage rows, and shared `ConfigCAS`
  digests intact, and refuses repeats with `MissingExtensionDelete`.
- `dropin::extension_delete::sql::tests::mssql_delete_refuses_owned_dbnames_without_mutating_state`:
  proves extensions carrying `DBNames-Ext-<prefix>` fail closed with zero mutations.
- `dropin::extension_delete::sql::tests::owned_storage_params_guard_refuses_extension_dbnames_and_scheduled_jobs`:
  proves extensions with `DBNames-Ext-*`, `<prefix>__*` params, or scheduled-job
  service groups fail closed before any write.
- `ibcmd-filedb` unit & integration tests (57 tests) and `dropin_cli::actual_file_extension_delete_removes_selected_registry_and_stage_without_touching_peers`.
