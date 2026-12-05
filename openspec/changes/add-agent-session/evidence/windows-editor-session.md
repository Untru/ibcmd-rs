# Windows editor and agent session checks

Baseline: `c737859d891b1ce6a7f376fa768bd6b9da18df8c`. Rust 1.95.0, no default features; pinned synthetic offline rows fixture. No native platform executable, application database, or credentials used.

Command: `cargo test --locked -p ibcmd-rs --test editor_server --no-default-features -- --nocapture`.

Result: **19 passed, 0 failed, 1 existing opt-in SQL integration test ignored**. This covers all Windows editor-server regressions in this suite and five new agent cases: persistent operation/reference equivalence (including repeated export plans and group selection), SQL admission refusals without opening a database, hard-link refusal, queued cancellation, and overlapping-root startup refusal. The Unix-specific file publication and symlink tests are not executed by this Windows run.

Sample measurement from that run: first tree request 5.6179 ms; five repeated tree requests in one open agent 13.5914 ms total; five fresh agent processes with initialize, same tree request and shutdown 226.9436 ms total (~16.7x difference). This is a small fixture and process-lifecycle comparison, not a claim about an ERP-sized database or SQL write performance. The output trees and read file match the independent offline reference.

The change only wraps existing own backend operations; no new SQL/profile admission is established by this test. Explicit positive live MSSQL staging/apply acceptance and full workspace gate are separate from the observed suite.
