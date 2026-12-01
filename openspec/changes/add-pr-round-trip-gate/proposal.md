# Fast pull-request round-trip gate

## Why

Issue #822 separates the portable conversion feedback needed before merge from the full post-merge and release checks. The #779 Windows job spent 9 minutes in workspace tests and 15 minutes in the root integration suites; the existing focused round trip took 36 seconds on a ready Linux binary in the #674 audit.

## What changes

- Run the existing combined corpus round trip as its own Rust test target on Windows PR runners.
- Publish retained, resolved, and new or changed results against pinned native exports and the reviewed gap baseline, even when the test rejects the candidate.
- Keep required Windows, OpenSpec and Quality statuses, and retire only the Linux PR requirement through the owner's branch protection rollout. Keep the full post-merge/manual matrix and standalone release workflow. Record setup, compilation and comparison durations rather than treating a timeout or a cache miss as a pass.
