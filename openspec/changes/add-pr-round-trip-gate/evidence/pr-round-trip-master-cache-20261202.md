# Trusted master compiler-cache seed and ordinary PR — #822

PR [#826](https://github.com/Untru/ibcmd-rs/pull/826) merged to master at
`a85946c8d9ced31ba81adff4d4e6fb929c3ad21c`. The exact merge candidate
`1647f268b97e94b0c048228b9cd49170486ac0d2` passed the required hosted checks,
independent review and full local gate (42/42; 5082 workspace, 638 root
integration and 961 root library tests, no failures). The full matrix on
its base `688adb8c9` passed all four platforms. No branch protection changed.

## First trusted seed

[Master run 46833067826](https://github.com/Untru/ibcmd-rs/actions/runs/46833067826),
job `Focused cache seed (Windows)`, completed successfully in 5:15 from
runner start, queue excluded. The compiler cache reported ReadWrite,
212 Rust misses and writes, zero hits or errors on its first cold build.
The dedicated Cargo cache was also saved. No PR wrote either persistent cache.

| Phase | Measurement |
|---|---:|
| Dependency fetch | 24.6 s |
| Pinned fixture checkout (overlapped) | 19.4 s |
| SQL trace tests (overlapped; 74/74 passed) | 44.9 s |
| Build | 172.4 s |
| Compare | 46.4 s |
| Compiler cache archive save | 11 s |

GitHub cache API confirmed key
`pr-sccache-v1-windows-x64-0.20.1-1.95.0-a85946c8d9ced31ba81adff4d4e6fb929c3ad21c`
at `refs/heads/master`, archive size 281,468,544 bytes.
The local compiler cache size was 283,091,728 bytes. All six round-trip
tests passed, diagnostic report SHA-256
`d96c9330381a5e4da60a7edc654c579911f54c830e4912710972faae5a9a1c96`,
138 known entries, four resolved, zero new or changed. The full offline
matrix on this master commit runs separately and is not implied by this
seed result.

## Ordinary PR control

This documentation-only change is a normal PR against the seeded master,
with no `ci:cold-cache` label, no changed Rust source, no special workflow
dispatch and the same required check, strict SQL trace suite, candidate
build, fixture checkout and comparison. It measures actual runner-start
duration including restore overhead.

The completed ordinary PR [#830, run 46834008731](https://github.com/Untru/ibcmd-rs/actions/runs/46834008731),
exact head `307536be0904835e18e1db314ec67d70f1e37e89`, base `a85946c8`,
passed the required Windows check in **2:41 (161 s)** from runner start
at 07:36:15Z to completion at 07:38:56Z (queue 3 s separately). Both
OpenSpec and Quality passed. The compiler cache restore log names the
exact master key above; the Cargo cache was also an exact hit. Stats:
ReadOnly, 44 Rust hits, zero misses, zero writes/errors; cache-save step
skipped. No candidate executable or successful test verdict was restored
in place of running Cargo and the tests.

| Phase | Time |
|---|---:|
| Compiler cache restore | 3 s |
| Cargo cache restore | 18 s |
| Dependency fetch | 11.2 s |
| Pinned fixture checkout (overlapped) | 21.1 s |
| SQL trace tests (overlapped; 74/74) | 43.7 s |
| Build | 23.1 s |
| Compare | 59.8 s |

All six round-trip tests passed. Report SHA-256
`d96c9330381a5e4da60a7edc654c579911f54c830e4912710972faae5a9a1c96`,
identical to the cold/seed reports (138 known, four resolved, zero new or
changed). The restore overhead and concurrent trace/fixture stage are
included in the observed job duration. This meets task 7 on a real
ordinary documentation-only PR. Large Rust changes or cache misses can
take longer; neither the cold measurements nor other unchanged optional
checks are claimed to meet the warm-job duration.
