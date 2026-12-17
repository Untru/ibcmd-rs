## 1. Release acceptance (#1201)

- [x] 1.1 Define candidate and fixture identity, expected scenarios, evidence and outcome rules.
- [x] 1.2 Render a local summary from existing round-trip reports and database receipts.
- [x] 1.3 Check missing, stale, duplicate, conflicting and complete evidence with automated tests.
- [x] 1.4 Document the command, a small example and the limits of the result.

Evidence: `python -B -m unittest discover -s tools/coverage -p test_release_readiness.py`. The [local example](../../../tools/coverage/release-readiness.md) returns 0 with both results and 1 without receipts. No real release measurements are implied.
