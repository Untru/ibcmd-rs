# Isolated descriptor observations

Keep the existing release-independent iter profile and run each measurement in a fresh process. Calibrate the original and candidate in the same environment. Use process accounting for CPU and peak resident memory. Report the measurement boundaries for phases explicitly. Peaks observed at boundaries are cumulative and do not quantify the allocations of one phase.

Collect correctness observations separately from timing. Compare the same input identities, output paths and XML bytes across worker widths and revisions. Keep a baseline with deferred states measurable while requiring the final candidate to be free of those states. Reuse the inventory and per-descriptor checks in the Rust test. A global total could hide a duplicate or missing row.

A static inventory of ValueKind and RefResolver consumers complements runtime tests. Static occurrences do not demonstrate executed paths. SQL acceptance and timing have separate windows. Timing comparisons remain evidence for review, with no automatic change to the release gate.
