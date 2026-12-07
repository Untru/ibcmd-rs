# PostgreSQL main export queries — implementation checkpoint (2026-12-03)

This is an offline adapter and shared-reader proof, not the final physical
PostgreSQL/native acceptance matrix. The candidate used the existing native
clean-room File row fixtures, served by a local test PostgreSQL wire adapter.
No typical configuration, newly created SQL database, platform process, or
private fixture was used. `7-export-query-pg` remains open for real PostgreSQL
8.3.27.2214 and 8.5.1.1529 native comparisons and unchanged storage readbacks.

## Failing first

On `1fa875157093dde98f28ede2fa02585601dcf57f`, the two new public CLI tests
failed for the intended reason: `export info/status/objects` resolved to the
unsupported-PostgreSQL error, exit 1 with zero connections in all six
flag/settings cases; the valid fixture info query returned 1 instead of 0.

An independent review caught two gaps in the first implementation. A new
implicit empty-source test failed with `failed to read the configuration's
compatibility mode: the Config table has no root row`. Another test provided
a false physical-table admission result: before the correction the CLI
returned 0 instead of -1. Both were fixed and re-tested.

## Verified behavior

- `cargo test --locked -p ibcmd-rs --test integration native_export_commands:: --no-default-features`:
  **31 passed, 0 failed**. The five PostgreSQL test functions exercise the
  public CLI with an empty PATH, one connection/transaction per query, exact
  active and complete prepared row views, both explicit empty XML dialects,
  implicit default empty info/status, changed and unchanged status output,
  unknown selection, nonempty missing root, six connection failures and all
  three rejected nonordinary-table queries. Entire inventory/object trees,
  BOM/status text, previously existing output and rollback sequences are
  compared, not just success codes.
- `cargo test --locked -p ibcmd-dump --lib postgres_infobase::tests`:
  **12 passed, 0 failed**. This includes one-use captured-generation transfer,
  independent probes, protected transaction sequence, ordinary-table refusal
  before data read, and stored-only save locking/proving only Config.
- `cargo test --locked -p ibcmd-rs --test native_export_status --no-default-features`:
  **20 passed, 0 failed, 1 existing optional private-corpus ignore** on the
  final shared admission implementation.
- `cargo clippy --locked -p ibcmd-dump --all-targets -- -D warnings` passed;
  `cargo fmt --all -- --check`, `tools/validate-physical-adapter-policy.ps1`
  and strict OpenSpec validation passed. No permitted adapter literal or
  coverage baseline was added or changed.
- Independent focused re-review: APPROVE after the empty-source and table
  admission corrections. The complete #817 merge acceptance remains open.

The protected reader begins a read-only repeatable-read transaction, locks
the selected public relations, proves ordinary local non-inherited,
unfiltered tables through `pg_class`/`pg_inherits`, then reads only these
schema-qualified relations. The same admission is used for metadata check.
Implicit platform detection transfers the one-use snapshot to the shared
inventory or object reader, including a truly empty source. Nonempty root
loss does not become an empty inventory. Every malformed admission response
fails closed. The real database concurrency and native write/read behavior
still need the physical acceptance run.

## Existing independently measured inputs

Native source evidence is in the fixture README and
`tests/fixtures/native-export-commands/manifest.json`. The following hashes
bind the exact existing repository assets used by the new tests:

| Fixture | SHA-256 |
| --- | --- |
| `file-infobase/tiny.1CD.gz` | `090455ade0bae8bb328bce6890db1d1dd4be204f3dce1081cc4f13da65652809` |
| `file-infobase/tiny-xml/ConfigDumpInfo.xml` | `2720b95bc65e732a12b0c0d4ed506da2d38638ca2461481f86e9fab51b795d4f` |
| `native-export-commands/empty-info-2.20.xml` | `d9e1739e465860bb72377119299cc362ad569950994ec8c349830884551477e9` |
| `native-export-commands/empty-info-2.21.xml` | `dfefbfc6b8b14f8844006c1797075e8745c97b48c5336d32818921de8fda2725` |
| `native-export-commands/change/database.1CD.gz` | `1f4fe5535c8eb930d1f52895c05d141bcea3012edb1c11b72711e6d7207fb39f` |
| `native-export-commands/change/full/ConfigDumpInfo.xml` | `8a5d3c06c383ff5ee63d23085718a403e4db0bc3cf3e1c30501ea6313aafd632` |

The tested unsealed development executable SHA-256 was
`5db1728e16005a0558c2e9818f65a59795e828f0660f681c9b121d36806557bb`.
For the physical PostgreSQL acceptance, rebuild the exact clean integrated
commit, record `build-info` and the executable hash, and retain both native
and candidate receipts in the laboratory. That run was not started while
the laboratory drive was critically full.

Use compact generated fixtures only: for each of 8.3.27.2214 and 8.5.1.1529,
compare native and candidate query results on empty, active and completed
prepared SQL copies. Include unchanged/changed status, explicit/implicit
profile, recursive and nonrecursive selection, unknown-object refusal and
ordinary-table/RLS negative controls. Compare complete raw service rows and
physical catalog before and after every native-free query. Keep the existing
File/MSSQL native command regression gate and do not use the product's own
output as the expected native result.
