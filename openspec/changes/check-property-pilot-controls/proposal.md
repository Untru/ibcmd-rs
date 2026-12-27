# Check the explicit controls in the property pilot

## Why

The #1437 pilot deliberately accepts observed changes and refusals. Its process
can succeed even when updating all four catalog properties fails. The original
comment-only update is missing from the maintained recipe.

## What changes

Add an opt-in check of the P0 controls on the three fixed profiles. Keep the
pilot's existing descriptive mode and its denominators. Report failed controls
with their profile and case, including the isolated catalog comment update.
Do not treat the check as proof of omission semantics, SQL apply or parity
for unrelated operations.
