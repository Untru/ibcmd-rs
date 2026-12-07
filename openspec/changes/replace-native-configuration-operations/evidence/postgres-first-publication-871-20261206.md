# PostgreSQL first publication — #871

## Scope

Base: `1e539c6a1bb31e4061c131acb820209ffe920e3f` (shared first plan,
checked PostgreSQL transaction and typed renderer). The historical first
executor `3624abea1` is the source of the adapter; the persistent-catalog and
namespace protections follow the relevant `e8fc71ead` / `9542e065c` evidence.
The historical destructive recovery command is **not** imported.

- Plan on a complete held configuration snapshot. For a structural plan,
  confirm rollback of the read-only preview and rebind exact source and
  preserved definitions/rows after acquiring the persistent catalog lockset.
  No permission changes, session termination or external executable.
- Use only typed renderer DDL, global generation/type reservations against
  the protected catalog, and checked command/row receipts. Reject unrepresented
  identity sequences, database event triggers, other unadmitted structure
  and missing permissions before publication.
- Write only changed service rows, preserving unchanged exact headers and
  payloads in place. Read back the complete planned snapshot, service
  definitions and preserved states, plus created physical definitions and
  final relation namespace. Commit requires the owned transaction receipt.
- Capture changed preimages (not untouched rows) in a separate binary pack
  and manifest before writes, with content hashes and plan fingerprints.
  Discard the artifact on precommit failure or rehearsal, retain it on an
  attempted commit. This is not a full database backup or an automated
  post-commit restore route.
- CLI: direct PostgreSQL `config apply`; explicit PostgreSQL
  `create --import/--load --apply` performs its usual create/stage then
  first apply and reports an unconfirmed last phase as failure. Empty
  validated stage is a checked no-op. Unsupported managed/extension,
  forced-dynamic or session-termination routes are refused.

## Verification performed on Windows

Failing-first CLI test on the base with only the changed expectation:

```text
cargo test --locked --offline -p ibcmd-rs --test integration dropin_cli::apply_words_and_refusals_are_the_platforms_before_anything_runs --no-default-features -- --test-threads=1
RED: 0 passed, 1 failed; PostgreSQL apply refused (exit 1), expected normal
missing-target failure (-1). Subsequent green: 1 passed.
```

The scoped local regression cycle:

| Command (all offline, locked, single test thread) | Result |
| --- | --- |
| `cargo test -p ibcmd-config-apply --lib` | 218 passed |
| `cargo test -p ibcmd-config-apply --test postgres_snapshot_protocol` | 20 passed |
| `cargo test -p ibcmd-config-apply --test first_publication` | 4 passed; both profiles, including simple Catalog and Document |
| `cargo test -p ibcmd-config-apply --test postgres_first_live --no-run` | Compiled, not executed |
| `cargo test -p ibcmd-rs --test integration dropin_cli:: --no-default-features` | 14 passed |

The new synthetic loopback case checks the executor's no-op route,
incomplete inventory and an unconfirmed COMMIT; existing cases exercise
rollback, failed/undrained sessions, cancellation, panic and ownership
continuity. Pure tests exercise global namespace collisions, the exact
changed-row delta and disposable/retained preimage artifacts. Subsequent
small review refinements avoid cloning the whole held snapshot and verify
the structural relation namespace before COMMIT.
The final own binary compile check
`cargo check --locked --offline -p ibcmd-rs --no-default-features --bin ibcmd-rs`
passed after these refinements. Formatting, strict OpenSpec validation,
the physical-adapter guard (four exact empty-inventory registrations),
and Git whitespace checks passed.

The four physical planner fixture XML files were read as small copies of
the blobs in pinned submodule `e059932b527bc6e7e3f33916a30c225039076588`:
`ddd28dc6fb5a366ccb0cf8fb4031eb7d83f22087`,
`0cfdadba9d02a1a48a4a619e256324202e4b406a`,
`f4dd7cf41c30b2f79a309885eaf5d924b7a12603`,
`e54e6e9d1028bf20ec11f0550de5498756923959` (17,522 bytes total).
No native platform executable was invoked.

## Remaining acceptance

Explicit local PostgreSQL test credentials were not configured. A normal
existing-server connection was refused for missing password; no credentials
or server settings were inspected or changed. A separate authorized
disposable SCRAM-only cluster plan was rejected by the tooling policy before
execution; no cluster, password file or database was created. The opt-in live
harness compiles and accepts only an explicitly named loopback disposable
staged fixture; it clones that fixture, rehearses, applies, repeats and
cleans its own database and scratch. **No live PostgreSQL first-apply,
structural DDL, rehearsal or parity result is claimed for this candidate.**
An actual first publication on 8.3.27 and 8.5.1 and its failure controls
remain required before #871 may be closed.

Existing-configuration migration, dynamic apply, extension apply and
post-commit guarded restoration are separate uncompleted acceptance work.

Integration review also required target-profile independence from the source
XML selector and configuration compatibility. Nonempty stage now requires
an explicitly named target platform, settings platform build, or actual create
result; an empty validated stage still succeeds as a verified no-op. The
offline nonempty-stage regression failed first at semantic stage parsing on
the former implicit-default route, then passed with the profile refusal,
confirmed rollback and absence of recovery artifacts. All 21 snapshot protocol
tests passed and the opt-in live harness compiled; no live test was run.
