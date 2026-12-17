# Report release readiness from declared checks

## Why

A round-trip receipt can prove file comparisons while a required database transition remains untested. Release review needs a denominator independent of the submitted receipts (#1201).

## What changes

Add a local, read-only report under tools/coverage. Compare a versioned checklist with observed outcomes, show evidence and outstanding checks, and return a failing status for missing mandatory evidence. Existing producers, branch rules and workflows stay unchanged.
