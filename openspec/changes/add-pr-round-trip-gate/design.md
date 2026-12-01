# Design

The existing `coverage_round_trip` runner remains the source of verdicts. Move it out of the large `integration` test target and share the native comparison helpers without copying them. It checks the combined configurations via CF and file infobase, CFE/EPF/ERF via their containers, and the existing CF class fallback. No live database, platform installation or new external dependency is needed.

Run the two required PR round-trip jobs in parallel with each other and with the short spec and quality checks. Preserve the full Offline E2E matrix for pushes to master and manual runs and the separate release workflow. Share trusted Cargo caches across equivalent runs where safe, but always build the candidate source. Fetch only the runner's locked platform dependencies and overlap the pinned fixture checkout with compilation; both must succeed before comparison. A completed diagnostic run is not always a passing run: publish the report before returning failure for new/changed gaps. Infrastructure errors or missing reports must fail closed, not become baseline entries.

Keep the native corpus and the gap file read-only. Gap identity follows the existing comparison contract (route, set, variant and first differing/refused file, or exact reasons for a whole-set refusal). Report every measured gap: reproduced exact entries, resolved entries, and regressions. Do not change the write policy of production commands. The known-gap file is reviewed independently of a failing PR.

Target 2–3 minutes from a runner starting, not including GitHub queue latency. Report cold and restored-cache timing separately; Cargo is allowed to finish a cold build, not hide it or reuse a stale binary.
