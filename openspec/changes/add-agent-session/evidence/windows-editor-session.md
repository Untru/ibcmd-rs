# Windows editor and agent session checks

Baseline: `c737859d891b1ce6a7f376fa768bd6b9da18df8c`. Rust 1.95.0, no default features; pinned synthetic offline rows fixture. No native platform executable, application database, or credentials used.

Command: `cargo test --locked -p ibcmd-rs --test editor_server --no-default-features -- --nocapture`.

Result: **19 passed, 0 failed, 1 existing opt-in SQL integration test ignored**. This covers all Windows editor-server regressions in this suite and five new agent cases: persistent operation/reference equivalence (including repeated export plans and group selection), SQL admission refusals without opening a database, hard-link refusal, queued cancellation, and overlapping-root startup refusal. The Unix-specific file publication and symlink tests are not executed by this Windows run.

Sample measurement from that run: first tree request 5.6179 ms; five repeated tree requests in one open agent 13.5914 ms total; five fresh agent processes with initialize, same tree request and shutdown 226.9436 ms total (~16.7x difference). This is a small fixture and process-lifecycle comparison, not a claim about an ERP-sized database or SQL write performance. The output trees and read file match the independent offline reference.

The change only wraps existing own backend operations; no new SQL/profile admission is established by this test. Explicit positive live MSSQL staging/apply acceptance is separate from the observed suite.

## Full local merge gate

`cargo xtask ci` on Windows at `9332466683bab7225bd599987870680093dc1de2`: **45 checks passed**, exit 0. Workspace crates: 5106 passed, 92 ignored; root integration suites: 657 passed, 5 ignored; root library: 966 passed, 7 ignored; all zero failures. The fixture validation, OpenSpec (including this change), Clippy, policy checks, focused Form suites and temporary-directory cleanup passed. Release build, native micro-corpus parity, SBOM and release audit are not part of this local command.

Independent critic reviewed the committed change and returned APPROVE. Master then advanced to `2d5a0b2ca9579550f12513b4c768670042629fd1`; none of the 15 agent-change files overlaps the 63 upstream files. The merge `fa80bcca3525c625b08d419ebebc7e629bb47224` preserved all agent-change files byte-for-byte. Final integration checks are recorded separately below.

Targeted final check on the merge result: `cargo test --locked -p ibcmd-rs --test editor_server agent_ --no-default-features -- --nocapture`: **5 passed, 0 failed, 0 ignored**, 15 other tests filtered. The same small-fixture timing in this run was 66.0117 ms for five repeated requests and 218.0178 ms for five separate agent sessions (~3.3x); host load varies. No live SQL write is claimed.
