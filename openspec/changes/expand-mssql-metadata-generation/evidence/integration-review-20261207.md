# Integrated review of #834 and #851

Master `adcd77c48a05a38a6a132359c6d555f51f5afec6`, #834
`0eb249b6f1218fc781eebd24a68da5cea3968c8f`, #851
`b068501976585cbe3698b1cc245a1558b402a3eb`. The former PR head is an
ancestor of the latter. Merge the latter once, rather than replaying its
ancestor independently. Both hosted heads had all seven applicable
checks green when inspected, but neither was integrated with the current
master. The single textual conflict in #851 was the physical-adapter
baseline. No GitHub mutation was made.

The baseline is reconciled per file, preserving all 13 master-only record
changes, including the PostgreSQL lifecycle additions. The unchanged
scanner matched 28 new entries; four previously proposed entries were
absent and were not added. Four authored superseded merge-base entries
remain removed. Every new active entry is documented in the policy guard
notes. No historical application payload or private binary was introduced.

The future observer instructions now use only `ibcmd-rs` for source
operations. Historical native measurements are retained as historical
evidence. The optional Windows observer is an external already-running
client, not a source-I/O fallback. The binary audit exception must be one
marker and exact reviewed source consumers and references. It does not
allow any other oracle marker or command. The Rust binary-boundary test
independently requires the exact reviewed consumer hashes and a single
compiled marker.

## Bounded verification

| Check | Result |
| --- | --- |
| Failing-first Python duplicate Windows observer marker test | RED: the authored audit admitted both occurrences |
| New source-boundary test on authored code | RED: no source-boundary check existed |
| `python -B tests/scripts/edt_release_audit_test.py` | GREEN: 20 tests, including modified consumer and added reference refusals |
| `tools/validate-physical-adapter-policy.ps1` on semantically reconciled baseline | PASS |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate expand-mssql-metadata-generation --strict --no-interactive` | PASS |
| `cargo fmt --all --check` after correcting the test formatting | PASS |
| `git diff --check` and staged diff check | PASS |

No duplicate full Rust compilation, actual managed process/network
operation, native source operation or live SQL run was performed for this
integration. The author recorded genuine measured platform 8.3.27.2342
controls, including retained generations, 509-row stage, guarded undo,
idle LIVE continuation and the held original ONLINE SQL-session receipt.
The last reported protected ONLINE live receipt uses `2c6536c3`; later
production corrections in `efbe65499` and the current integration still
need exact live controls. The default Rust binary marker test and release
archive audit also require the actual integrated Windows build. Do not
accept either PR as ready before those gates, full integrated CI and fresh
independent review. The wider #409 and #345 scenarios remain open.

## Local custody

The dedicated integration worktree has no build target and each Python
RED/GREEN scratch directory and policy scratch directory was verified
empty and removed immediately. The standalone format/spec invocation
initially required one rustfmt correction; it also created 1,474,080 B in
the uniquely owned `F:\ibcmd-851-fmt-spec-temp-20261207` scratch directory.
No reparse points or active process references were observed; recursive
deletion was blocked by execution policy, with no bypass attempted. It is
not a source, report, database or required artifact. All checks here were
offline or read-only; no SQL database or process resource was provisioned.

The free-space snapshots on F: (bytes; other processes concurrently use
this volume) and the status of the allocated scratch directory per cycle:

| Cycle | Before | After | Scratch |
| --- | ---: | ---: | --- |
| Physical policy | 244524032000 | 244524032000 | 0 B, removed |
| Python RED | 243836702720 | 243823861760 | 0 B, removed |
| Python GREEN | 243387633664 | 243339681792 | 0 B, removed |
| First format and spec | 242970005504 | 242771628032 | 1474080 B, policy blocked |
| Final format | 241879502848 | 241356935168 | 0 B, removed |
