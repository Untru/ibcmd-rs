# Typed structural decision — #817

`restructure::s1::decide_plan` exposes the existing pure S1 decision before
SQL rendering. Its classification, two-decoder agreement, deletion handling,
extension admission and unexplained-blocker checks are unchanged. The existing
MSSQL `decide` calls this decision and renders its admitted plan through the
same `phase_of` function, retaining the original rendering-error refusal.

All 14 S1 gate tests pass, including the existing positive and refusal cases.
The added typed-consumer case checks the stored synthetic catalog's new
50-character variable string: its native default is an empty string, and
existing ID values remain bound to the explicit source table/column. An
additional unexplained mutation still prevents a typed result. The legacy
fixture has no service-cache rows and retains its existing test-only cache
options; this test does not establish full backend cache publication.

All-target clippy, the physical-adapter guard and strict OpenSpec validation
pass. Receipts: `typed-s1-decision-tests.log`,
`typed-s1-decision-clippy.log` and `typed-s1-decision-policy.log`.

This increment extracts a reusable decision only. Binding actual File/PG
structural facts, service output and complete physical migration remain
unfinished. No SQL is translated, no new external dependency or numeric
parser slot is introduced, and no new structural CLI success is claimed.
