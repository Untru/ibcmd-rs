# Integrated configuration commands — 2026-12-06

Integrated heads: first executor review `1f1248d0356417c808da520be77314bf83422ad0`,
generation-id `324477d746f8ef1a83cc65fd5a96a2868c2776ac`, reset
`4534a27c0ddb4f72544563b3ea1f865d0d758e72`, CF load
`1de76335a94837d550cb25f25db46729dd753d6c` plus owner binding, and combined
create/apply `d8b54436eb1785b5cedb115d22fd118855c72267`. Their shared route
and service-parser conflicts were resolved without changing existing policy
allowances. The baseline has 358 registrations versus 353 in the first
executor integration; the five added registrations have no occurrences.

Verification (Rust 1.95.0, Windows, `--locked --offline`, debug):

- Source CF mismatch RED, four ordinary CF tests GREEN; shared exact/native
  versions parser tests 8/8, snapshot 13/13, reset admission 6/6 and reset
  protocol 2/2.
- `cargo test -p ibcmd-dump --lib generation_id` — 9/9, including the
  integrated PostgreSQL provider; `--lib postgres_infobase::` passed.
- `cargo test -p ibcmd-rs --lib dropin::generation_id:: --no-default-features`
  — 3/3; own combined create unit tests 4/4 and complete route census passed.
- After integrating first-executor review corrections: `cargo test -p ibcmd-rs
  --test integration file_infobase:: --no-default-features` — 33/33.
- Separate native status harness: `cargo test -p ibcmd-rs --test
  native_export_status --no-default-features` — 16 passed, 1 existing ignored.
- Strict workspace-crates Clippy (`--all-targets -- -D warnings`) initially
  caught an obsolete lint expectation after adding a second test module.
  Both test modules moved below the implementation, preserving the tests;
  strict Clippy then passed. Formatting, policy and OpenSpec passed on the
  integrated route prior to this documentation change; exact full CI remains
  the required merge gate.

No live SQL acceptance is implied by synthetic transaction tests. All actual
tests use owned File fixtures or an in-process synthetic protocol peer, not
native tools. The five temporary pinned fixture copies were hash-matched to
the committed submodule. After the cycle the build target (3,272,428,445 B),
five exact copied inputs (18,854 B) and empty dedicated temporary directory
were checked for active owned processes and reparse points. Cleanup command
was tool-policy rejected without execution; no deletion was claimed or
restriction bypassed. Retain the target only for the immediately following
integrated module tests; otherwise clean by the approved project procedure.
