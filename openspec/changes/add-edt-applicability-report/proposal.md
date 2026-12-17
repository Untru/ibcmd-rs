# Prioritise missing EDT witnesses by evidence

## Why

The common inventory in `edt-missing.json` includes properties and scalar
values that have never been shown on an extension. Its raw totals alone
cannot tell #577 which fixtures to add next (#1202).

## What changes

Add a read-only analysis of the four XML groups. Separate properties and
values, show evidence for admissibility and exclusions, and report ownership
where the native descriptors establish it. Keep the original inventory,
snapshot and CI checks intact.
