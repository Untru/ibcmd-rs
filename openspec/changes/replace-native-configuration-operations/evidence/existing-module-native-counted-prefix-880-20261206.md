# Existing ordinary module apply — native counted-prefix compatibility (#880)

Base `043818f9866270de889c8c739de99cc93e6bbcf5`. The established ordinary
database map grammar is documented in [the #876 follow-up](config-reset-876-20261206.md#native-database-counted-prefix-follow-up):
the #390 database controls measured an active generation count deficit of
one and a native staged count deficit of two. The held tests below generate
such maps on small own configurations, retaining every named pair. They do
not run or copy a native database tool or a live SQL service.

## Failing first

`cargo test --locked -p ibcmd-rs --test integration file_infobase::own_file_existing_module_apply_accepts_native_counted_prefix_on_both_profiles --no-default-features -- --nocapture`

0/1 on the base: own create/import/first apply succeeded on 8.3.27.2214, but
the subsequent ordinary edited stage refused at the physical snapshot:
`Config.versions: versions: 4 entries (and the generation) but the header says 4`.

## GREEN

`cargo test --locked -p ibcmd-rs --test integration file_infobase::own_file_existing_module_apply --no-default-features -- --nocapture`

2/2 test functions, each running 8.3.27.2214 and 8.5.1.1529. The exact writer
map case is unchanged. The native-prefix case promotes the complete prepared
raw rows with their exact headers (including the unchanged count prefix),
exports the edited module, checks the complete staged/active source tree,
preserves unrelated user data and index, Params, schema, retained Files, and
the whole previous File backup, advances the existing mobile-version ring,
and repeats without another write or an explicitly named platform. Refusal subcases at both profiles:
first/generated map with a native prefix, oversized declared count, complete
but unbound nonnil tail, reused active generation, and a valid service
envelope whose compatibility differs from the actual root descriptor.
Every refused File operation leaves both database file and backup unchanged.

`cargo test --locked -p ibcmd-config-apply --test postgres_existing_protocol --test file_snapshot --test snapshot --test postgres_snapshot_protocol`

- Existing PostgreSQL module executor: 1/1 test function, including both
  native-prefix positive platform cases with exact physical postimage and
  empty-stage repeat, and native invalid count/unbound tail/compatibility
  mismatch, wrong physically listed root descriptor and dynamic physical
  alias refusals before any DML. Existing protocol failure, rollback,
  rehearsal and registration coverage remains green.
- File snapshot: 18/18. Snapshot: 13/13. PostgreSQL ownership/receipt
  protocol: 21/21.

`cargo test --locked -p ibcmd-config-apply --lib config_reset::tests`: 6/6.

`cargo test --locked -p ibcmd-restructure --lib native_counted_prefix_keeps_all_pairs_and_exact_contract_stays_exact`: 1/1.

Scoped `cargo clippy --locked -p ibcmd-config-apply --lib --tests -- -D warnings`,
physical-adapter policy and OpenSpec 1.6.0 strict validation passed. No policy
baseline change. This ordinary existing-module compatibility does not admit
dynamic generations or unmodeled metadata transitions, nor establish live
PostgreSQL/MSSQL or broad corpus parity. The primary #880 acceptance remains
open where live verification is required.
