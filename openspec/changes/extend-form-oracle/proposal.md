# Extend the managed form oracle

## Why

The first matrix for #1622 leaves gaps in class and interface coverage.
A single control cannot establish where a shared property works.

## What changes

Add an independent Python planner, native measurement runner, evidence
builder and replay check. Keep the published matrix immutable.

Run a bounded diagnostic sample before collecting a matrix. Preserve
structural changes, distinguish unstable controls from probe effects, and
allow replay to resume after a failed native invocation.

Publish control-relative paths, ownership, omission evidence and compact
per-build results. Preserve the original timeout through interrupted
recovery and allow the operator to retry guarded probes.

Choose events by host, isolate failed host checks and keep region coordinates,
nested shift warnings and refusal counts in compact output. Identify owners
separately from replay keys and distinguish child identities from property slots.

Measure event presence and handler text separately for each host and name.
Reuse completed pairs when extending a collection. Preserve per-name wires,
list coordinates and handler slots in both reports. Compare omissions by
host across the supplied builds and keep the coordinates of rewritten inputs.
