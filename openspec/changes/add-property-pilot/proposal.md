# Replay the five-property pilot

## Why

#1437 observed different results when removing a tag on creation and update.
The aggregate counts cannot identify the input, previous state or operation
behind a single observation. #1468 needs those distinctions for later fixes.

## What changes

Add an offline measurement and tests for five properties on three pinned
profiles. Keep historical totals for comparison. No writer changes, baseline
updates, native platform runs or additional merge requirements.
