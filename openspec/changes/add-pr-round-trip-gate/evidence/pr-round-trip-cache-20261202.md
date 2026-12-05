# Focused Windows CI cache measurements — #822

Follow-up PR #826, base `bb7e97a5e5db931ed56b42db6058683b545dd638`,
Rust 1.95.0, standard `windows-latest` x86-64 MSVC runners. The existing
`coverage_round_trip` target, pinned native files and gap baseline were not
changed. All comparison runs use the locked candidate built by Cargo. The
public oracle remains `c867cbe9eff03a001968f615324a11e0986375c0` and the
baseline blob is `e97c5fe63d9a3a7651fe4c3cedd30f1ba9d0302b`.

## Hosted measurements

Each complete result below passed all six tests. Durations are from runner
start (queue excluded), not just the test command. The runner hardware and
network vary, so the table is evidence of specific runs rather than a
guaranteed speedup.

| Candidate and run | Normal job | Isolated cold job |
|---|---:|---:|
| [00424a5a5, omit local crate debug info](https://github.com/Untru/ibcmd-rs/actions/runs/46808588820) | 4:36, old cache restored | 5:52 |
| [88762b00f, pinned COFF linker and hot dependency optimization](https://github.com/Untru/ibcmd-rs/actions/runs/46809523921) | 5:45, restored incompatible old link artifacts | 4:30 |
| [99d3fa2b5, separate focused cache namespace](https://github.com/Untru/ibcmd-rs/actions/runs/46810590430) | 6:42, cache miss | 5:42 |
| [be6ebb38, same-runner dependency-warm replay](https://github.com/Untru/ibcmd-rs/actions/runs/46811557297) | 5:30, cache miss | 5:12 to cold comparison completion; 5:16 through publication |

The new namespace has not yet been populated by a successful master push.
The normal jobs on its unmerged candidates are therefore **not** restored,
compatible-cache measurements. No PR saves the persistent cache. Neither
the old full-matrix cache nor the full matrix/release checks are modified.

### Same-runner control (`be6ebb38`)

| Phase | Normal, new namespace miss | Cold |
|---|---:|---:|
| Runner queue | 4 s | 4 s |
| Fetch locked dependencies | 18.8 s | 9.1 s |
| Pinned fixture checkout (overlapped) | 29.8 s | 26.7 s |
| Compile candidate and test target | 211.5 s | 187.6 s |
| Compare | 49.1 s | 85.7 s |

After the cold comparison and publication, the opt-in job cleaned every
local path package from its isolated Cargo target, including the candidate
executable (0.4 s). With dependency artifacts retained, a fresh candidate
build took 104.3 s and comparison 87.3 s: 191.6 s combined, excluding
startup, dependency fetch, cleanup and a hosted cache restore. This is a
dependency-warm replay, not a new runner's total duration. The complete
labelled benchmark job duration (8:35) includes both checks; an ordinary
PR never runs the replay.

All nine report files (normal, cold and replay) are byte-identical:
SHA-256 `99188c023a5df177314b92480a239a41c1f4a64ab7f4ea9b98f05af9f17c0539`.
Each contains 139 exact known entries, 3 resolved entries and zero new or
changed entries. Artifacts `pr-round-trip-Windows` and
`pr-round-trip-Windows cold-cache` contain the build/test log, profile,
report and, on `be6ebb38`, per-phase timing receipts. The replay report
must pass and match the cold report. No installed 1C or live SQL was used.

## Remaining budget

The best observed cold check was 4:30. The same-runner dependency-warm
rebuild did not meet three minutes even without setup or cache download.
The labelled benchmark demonstrates cache isolation and equal conversion
verdicts; it does **not** establish the two-to-three-minute acceptance
target. A compatible master cache must be populated before measuring an
ordinary restored-cache job. Further reduction needs to address workspace
compilation (e.g. an approved compiler-level cache), not skip a test or
reuse a previously compiled candidate executable. Issue #822 stays open.

## Verification

`cargo xtask ci --keep-going`: 38/38 passed on the unchanged Rust and
fixture tree during the follow-up; 5062 workspace crate tests, 632 root
integration tests, 955 root library tests, zero failures. The canonical
local debug binary SHA-256 was
`064ad1bc92095f69daab5af661f402fe898729a70ee855db01ab940ed53d758a`;
this is not a hosted optimized-profile binary hash. The final changed
workflow controls were rerun directly (6/6), as was strict OpenSpec;
lane selection passed 15/15. An independent critic approved `be6ebb38`.
Its normal and explicitly isolated Windows checks, OpenSpec, Quality,
format, evidence harness and both VS Code jobs passed. The full master
matrix on base `bb7e97a5` also passed all four platforms. As before, the
local command does not claim to run the hosted release audit or packaging.
