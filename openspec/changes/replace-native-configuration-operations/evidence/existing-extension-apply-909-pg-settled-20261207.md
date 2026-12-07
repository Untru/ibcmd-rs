# PostgreSQL settled named extension apply — #909

Base master `fa8a3b88d4a416be39681d8ed07bdd91eff28696`.

## Implemented boundary

The actual public `infobase config apply --extension` PostgreSQL dispatch
previously rejected even a strictly settled named existing extension. It now
checks exact 8.3.27.2214 / 8.5.1.1529 and requires the entire extension stage
to be empty, in the existing held read-only repeatable-read transaction. It
validates the complete ordinary registry and all held row epochs, every
active CAS graph and root Version, the independent full physical CAS header
census, the settled main/schema state and the held base descriptor graph.
The existing snapshot owner checks relation identity and SQL completion.
Only after confirmed COMMIT is the result a no-op, with zero consumed and
new rows. No new CAS entry, stage deletion or registry change is possible.
Any prepared row or unclassified CAS filename remains a refusal. Managed,
mixed File/SQL targets, unmeasured builds and session termination refuse
before connecting. The PostgreSQL dispatch also binds its resolved backend,
so re-resolution cannot select a File/MSSQL writer.

## Independent witness audit

The retained ordinary PostgreSQL registry native list/create/info control
index `sql-replay-c98cff074f/run-index.json` has SHA-256
`dae62000f0dcf34a94ea5c2e9e45fde85c2f5a2ad1da3b27127e89ed97967f97`.
Its two complete successful per-profile manifests independently hash to:

| Exact profile | SHA-256 |
| --- | --- |
| 8.3.27.2214 | `856a266686b181f09c93b9df5a14bca91363b3fe3881e90ddddd90f6d4f9f16a` |
| 8.5.1.1529 | `37a862367b65d1facb1f3be85cb7b32f90788ea0c798c7cef737d67b519e43b2` |

They include initialization, ordinary extension registration, flags, empty
and populated registry observations, list/info repeats, and cleanup. No
prepared content publication or final-marker lifecycle was measured there.
The retained PostgreSQL property and bundle-stage manifests describe their
own separate scopes; neither supplies this missing independent publication
observation. The existing File and MSSQL publication witnesses therefore
are not substituted for a PostgreSQL writing rule.

## Verification

Failure-first on the base production code with the added root regression:

```text
cargo test --locked -p ibcmd-rs --lib --no-default-features postgres_named_apply_settled_noop_requires_complete_held_ordinary_graph -- --nocapture
```

RED, 0/1, on the first 27 coordinate: command exit 1, diagnostic
`PostgreSQL apply расширения ещё не реализован`, expected exit 0.

The same test on the candidate passed the initial 20 coordinates. It is
implemented as synthetic PostgreSQL wire responses from the existing
clean-room CFE, registry fixture, and base descriptor graph, including
ordinary multipart CAS. Tests assert the actual read-only BEGIN, held
snapshot and confirmed COMMIT/ROLLBACK receipts, correct JSON outcome and
absence of every DML statement. The candidate then adds missing selected
identity and wrong source profile, plus preconnection managed and mixed
backend refusals. These are transport/command regressions, not new live SQL
or native postimage parity.

Final command on the complete candidate:

```text
cargo test --locked -p ibcmd-rs --lib --no-default-features -- dropin::extension_save::sql::tests:: dropin::extension_bundle_import::postgres::tests:: dropin::extension_update::sql::tests:: --test-threads=1
```

15/15 passed, 0 failures. The 24 named apply held-wire cases comprise two
settled no-ops and 22 refusals: prepared state, wrong or unavailable active
graph, wrong peer epoch/Version, full CAS census, selected identity/profile,
base graph, relation identity, payload and completion failures. Eleven direct
preconnection option refusals and the explicit resolved-backend mismatch
also passed. Existing named/bundle export, first-install inventory, stage
and property transport tests remain green.

OpenSpec strict validation and physical-adapter policy passed. One first
candidate test attempt was cancelled due to the test acquiring the same
engine mutex as the public CLI, leaving only a 2-byte synthetic settings
file. Removing the redundant test mutex fixed the harness. The exact
owned scratch was removed before rerun.

`cargo fmt --all --check` and `git diff --cached --check` passed.
`cargo xtask affected` identified the root suites and full combined CI;
the integrated candidate's `cargo xtask ci` and independent review remain
the merge gates. No additional tests were ignored or gated.

## Cleanup ledger

Each command used a newly absent, dedicated test temporary directory; after
completion the root and all generated files were independently verified
absent. The sole interrupted harness had a 2-byte file, removed immediately.
No disposable database was created. The dedicated OpenSpec package cache
(63,737,267 bytes) was removed immediately after validation. The test build
cache (1,532,374,254 bytes, 2,511 files) was retained only for the immediately
following test commands and `affected`, then `cargo clean --target-dir`
removed it and absence was verified. No reparse point or active process
used either cleanup target. F-disk free space before build-cache cleanup
was 255,559,942,144 bytes and afterwards 257,022,476,288 bytes; other agents
were running concurrently.

## Remaining scope

Positive live PostgreSQL acceptance still requires a legitimate settled
active ordinary extension fixture. A content-changing apply additionally
needs independent clean-room before/staged/applied PostgreSQL observations
on both exact profiles, covering the selected content/registry publication
epoch and clock, final-marker presence/absence and lifecycle, retained
ordinary service state, stage consumption, and repeat. No such captured
transition was found in the audited registry, property or bundle-stage
history. The prepared route continues to refuse without modification.
No native executable, database, registry seed, external runtime or security
change was used by this increment.

## Preconnection refusal follow-up

The named PostgreSQL route must retain the main route's refusal of a session
termination message (even with `--session-terminate=disable`) and a file
recovery backup. An independent review found that the early branch bypassed
both checks. The shared option guard now runs before dispatch and also before
accessing the actual resolved PostgreSQL extension backend.

RED on the initial candidate, with the new test only:

```text
cargo test --locked -p ibcmd-rs --lib postgres_apply_refuses_unsupported_session_message_and_backup_before_connecting --no-default-features -- --nocapture
```

0/1, `opened database for named=true --session-terminate-message=x`.
The old route reached the synthetic wire and failed on an unrelated held
Version mismatch, not the unsupported option. After the fix, both main
and named commands refuse both options with the original diagnostic and no
connection. The wire harness also records an accepted connection even if it
issued no SQL. The complete targeted command above passed 16/16 (including
the new four-coordinate option regression).

Each run used an independently checked absent owned scratch directory;
both were empty on completion and removed immediately. No database or SQL
backup was created. The dedicated build cache was retained solely for the
immediate second run, then 2,500 files (1,527,288,245 bytes) were removed
with `cargo clean --target-dir`; no reparse point or process used the
target, and absence was verified. F-disk free space was 259,454,955,520
bytes before the RED build, 257,843,388,416 bytes after RED, 257,843,212,288
bytes before final cache cleanup, and 259,303,272,448 bytes afterwards
(other agents were running concurrently).
