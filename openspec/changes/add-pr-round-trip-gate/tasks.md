# Tasks (#822)

- [x] 1. Extract the focused round-trip target; preserve native corpus selection, routes and comparison rules.
- [x] 2. Report known, resolved and new/changed outcomes, including a negative test and nonzero status for regressions.
- [x] 3. Route PRs through the focused Windows job with the existing Windows status name; keep complete master, manual and release checks.
- [x] 4. Verify the focused target, strict OpenSpec, workflow routing, failure reports and full gate; record hosted Windows timing with cache state identified.
- [x] 5. Owner rollout: retire only the Linux PR requirement after the three retained statuses pass on the Windows-only candidate.
- [x] 6. Measure the optimized focused round trip with restored and empty Cargo caches; replay a rebuild with only dependency artifacts on the same runner, and retain reports and phase timings (see cache evidence).
- [x] 7. Establish an actually restored, compatible trusted-master cache on an ordinary PR and meet the 2–3 minute runner-start budget without weakening the check (PR #830, actual 2:41, exact cache hits and unchanged native report; see master-cache evidence).
- [x] 8. Validate the pinned compiler cache in isolated cold and compiler-warm replays, including hit statistics, equal reports, read-only PR policy and restricted master persistence (sccache evidence; actual master save still belongs to task 7).
