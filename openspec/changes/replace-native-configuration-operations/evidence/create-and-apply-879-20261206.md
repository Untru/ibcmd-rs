# Own combined create and apply (#879) — 2026-12-06

Base: first executor integration `e35a6c63d9cdb71476e18b3a214346bf57c807eb`.
The RED commit `8d655c377` replaces the parser's former unsupported-option
expectation and adds a CLI regression. The unsupported MSSQL route initially
failed both expectations before any database connection.

The implementation resolves the actual SQL destination before creation,
pins the created database and profile for the existing own apply executor,
and reports the completed creation separately from the subsequent apply.
The File route retains its exact requested path; PostgreSQL retains its
checked create executor. No new external command or dependency is involved.

Verification on Windows, Rust 1.95.0 (`--locked --offline`, debug):

- `cargo test -p ibcmd-rs --lib dropin::create_apply::tests --no-default-features`:
  4 passed, including both SQL storage types and both target profiles,
  explicit destination resolution, managed/external-tool refusal, and
  persisted successful/failed apply reports.
- `cargo test -p ibcmd-rs --test integration dropin_cli::mssql_create_apply_reaches_target_validation_before_any_connection --no-default-features`:
  1 passed; the genuine CLI reaches own target validation without a SQL
  connection or native tool.
- `cargo fmt --all`, physical-adapter guard, strict OpenSpec validation: pass.

The SQL success/report tests are synthetic. Live MSSQL and PostgreSQL
create-and-apply and data-preservation acceptance remain outstanding; no
live SQL result is implied. No temporary infobase or export was created.
The exclusive test temporary directory was checked empty after the run;
the dedicated build cache is retained for the immediately following
integration gate and will be cleaned before handoff.
