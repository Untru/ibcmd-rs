# Read-only declarative separator inventory (#882) — 2026-12-06

Recovered historical #821 contract `17469fc43` and public RED tests
`6958bf5d5`, the typed CommonAttribute property from `444f8c0d0`,
`9875d4330`, `fbec3f241`, and their clean-room generated fixture recipe.
Rather than copy an obsolete duplicate SQL transport, use the current
checked #874 PostgreSQL capture and #875 held MSSQL physical census, with
the File read-locked descriptor. `ConfigSave` must be genuinely empty;
the output is a complete declaration-name inventory, not runtime data or
values, and is emitted only after all metadata checks finish. SQL Server's
shared transaction-state correction is part of the preceding integration.

Actual RED on branch commit `5d57f1f0e`: 0/2 public CLI tests, both
refused the previously unsupported command. GREEN on the implementation:

- `cargo test -p ibcmd-rs --test integration dropin_cli::data_separation_list --no-default-features`:
  both actual empty File/profile reads and application-auth/remote refusal.
- `cargo test -p ibcmd-dump --lib data_separation` — 5/5, including
  generated `2.20`/`2.21` metadata, both-profile actual synthetic stored
  File reads and unchanged file bytes, pending-stage refusal, and positive
  and negative SQL Server/PostgreSQL protected protocol fixtures.
- Shared PostgreSQL snapshot reader suite — 25/25; generation-id — 9/9;
  complete CLI command census passed; strict workspace and scoped crate
  Clippy all-targets with `-D warnings`, rustfmt, physical-adapter guard,
  strict OpenSpec all green.

The fixture roster consists of independent `ZРазделитель` and simultaneous
`ASeparator` plus a non-separating attribute; results preserve metadata order.
No runtime user/session/tenant records, permission changes, native source
operations, or real SQL mutation. Exact native stdout parity and live SQL
acceptance remain open. The only baseline change is one empty production
path registration; no prior allowance grows.

Cleanup: all generated `.1CD` and backup copies owned by the test Drop
guards were removed. Verified own target `ibcmd-879-command-next-target`
(3,335,855,096 bytes, 5,189 files) removed with `cargo clean`; nine exact
hash-matched temporary fixture files (26,614 bytes, including the prior
cycle's reused inputs) removed and their absence verified. Dedicated
temporary directory absent. F: free 241,155,850,240 bytes before build-cache
cleanup, 244,074,864,640 immediately after (other agents concurrent).
The small working tree is retained for the immediately following integrated
merge; the pinned full verification checkout/cache is reused for the next
strict gate, not cloned again.
