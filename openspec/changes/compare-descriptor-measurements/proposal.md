# Compare descriptor measurements across revisions

## Why

#1488 needs comparable measurements of the IR migration on the same inputs as #1470. The current runner relies on wait4 and its medians omit the per-object correctness checks.

## What changes

- Support the same isolated measurement on Windows and retain Linux and macOS.
- Record input provenance, raw repetitions, separate descriptor observations and a reviewable inventory of IR consumers.
- Compare baseline and candidate results without modifying fixtures, production code or CI thresholds.
