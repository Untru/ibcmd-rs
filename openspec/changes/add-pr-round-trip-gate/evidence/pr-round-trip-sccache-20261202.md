# Focused Windows compiler-cache controls — #822

PR #826, updated base `f0b676e966d8b1645289e8c6d5e46d6c4abd27a6`.
Rust 1.95.0, standard Windows x64 MSVC target and the previously measured
focused COFF profile. Approved CI-only tool: sccache 0.20.1, official
[release](https://github.com/mozilla/sccache/releases/tag/v0.20.1), Windows
zip SHA-256 `ca500a01139e9af8d5f5a5e69b6a0dd941ed79ed3399a91cc35bba484fe732fa`.
GitHub cache restore/save action pinned to v4.3.0 commit
`0057852bfaa89a56745cba8c7296529d2fc39830`. No production dependency,
binary, release profile, test corpus, or gap baseline is changed by this PR.

The updated base pins the public fixture commit
`b9147cbc08fde8d7816f4dcdd7a2511f0d5a8549`, coverage tree
`900a13abdf1b9c72fdec5d60122b6328ec1b6592`. The baseline remains Git blob
`e97c5fe63d9a3a7651fe4c3cedd30f1ba9d0302b`. The updated pinned corpus/base,
not the cache tool, accounts for the change in diagnostic counts relative
to the preceding cache evidence.

## Actual hosted runs

| Candidate | Normal job (new namespace miss) | Isolated cold through publication | Warm replay build + compare |
|---|---:|---:|---:|
| [0d51d434](https://github.com/Untru/ibcmd-rs/actions/runs/46819731433) | 7:06 | 6:03 | 15.8 + 62.5 = 78.3 s |
| [e5a6f2c6](https://github.com/Untru/ibcmd-rs/actions/runs/46821064954) | 7:05 | 6:18 | 19.3 + 68.3 = 87.6 s |

The cold labelled job's total duration also includes the warm replay; it
is not the cold-only duration. Both normal jobs reported **ReadOnly**, zero
hits (empty compatible namespace), 212 Rust misses, zero cache writes and
zero cache errors. On each isolated cold build, sccache started empty and
reported zero hits, 212 Rust misses and 212 writes into disposable storage.
After cleaning every local Cargo package and checking the candidate exe
was absent, the warm replay reported **44 Rust hits, zero misses, zero
writes and zero errors**. The first cold build took 250.3 s then 15.8 s on
the same runner (15.8x faster); the second took 264.2 s then 19.3 s (13.7x).
Non-cacheable work still runs. Compilation outputs are content-addressed;
no candidate binary or test result is reused instead of running tests.
The cold compiler cache size was about 283.1 MB, below the 1 GiB cap.

Final `e5a6f2c6` phase receipts:

| Phase | Normal miss | Cold |
|---|---:|---:|
| Runner queue | 3 s | 3 s |
| Dependency fetch | 28.8 s | 13.4 s |
| Pinned fixture checkout (overlapped) | 29.8 s | 31.7 s |
| Strict SQL trace tests (overlapped) | 54.1 s | 59.2 s |
| Build | 280.3 s | 264.2 s |
| Compare | 63.3 s | 67.4 s |
| Warm replay clean (separate) | — | 0.4 s |
| Warm replay build/compare | — | 19.3 / 68.3 s |

Both the normal and cold trace logs report 74 tests passed. The suite now
runs concurrently with the fixture checkout and build in the focused job;
both background jobs must complete successfully before comparison and
cache save. The full Windows matrix's trace step is unchanged. The
compiler-warm replay is still an in-run benchmark, not the total time of
a new runner restoring the trusted cache. Only a successful master push
can populate the persisted compiler cache; task 7 remains open until
a compatible restored-cache normal PR achieves the 2–3 minute target.

All six normal/cold/replay report files are byte-identical, SHA-256
`d96c9330381a5e4da60a7edc654c579911f54c830e4912710972faae5a9a1c96`.
Six round-trip tests passed each time: 138 known entries, four resolved,
zero new/changed entries. Both runs' compiler-cache JSON receipts, phase
timings, profile and full diagnostic report are retained in the workflow
artifacts. The `e5a6f2c6` artifacts also include trace logs and timing
receipts; `0d51d434` retains its trace output in the standalone job-step
log. No installed 1C or live database is used.

## Local controls

The same checksum-verified sccache executable was exercised with pinned
rustc on an isolated one-function Rust library:

- Unchanged source: one miss, one subsequent hit, one cache write; original
  rlib SHA-256 `7d18ba90f246a496ed4ab58862650ad9f9b2be7eadb80e3e527da8e6d520af53`.
- Changed function result from 822 to 823, fixed compiler arguments and
  read-only mode: one miss, no hits or writes, different rlib SHA-256
  `7d00e18d58504650d93ca42bd79533edb11a2db20f6cc1ee191ab5c2421adb17`.
- Restored source content in read-only mode: one hit, zero misses or writes,
  exactly the original rlib hash.

Workflow controls: 8/8 passed, lane selection 15/15, strict SQL trace
tests 74/74, strict OpenSpec valid. Cache-policy and parallel-trace
controls failed on their respective previous workflows as expected.
Independent critic approved both implementation candidates, including a
PowerShell background-job failure control. The product/release code and
the upstream full matrix were not altered relative to the updated base.
