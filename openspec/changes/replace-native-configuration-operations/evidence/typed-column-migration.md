# Typed column migration

Existing restructuring plans now retain `TablePlan.copy_values`, aligned with
`insert_columns`. A value names its physical source table and column, or carries
a native default, the logical result type and an optional owning-table folder
predicate. `AlterColumn` retains the corresponding `value_model` and predicate.

Boolean, reference, table key and raw binary defaults remain distinct. The
logical empty date is not replaced with SQL Server's offset storage date. Empty
value-storage bytes are available as a shared typed protocol constant. Nullable
defaults with no measured folder predicate and unsupported conversions still
fail during planning. Rendering refuses missing or ambiguous table bindings.

The compatibility MSSQL copy expressions, scalar defaults and predicate markers
are rendered from these models at construction. Neither File nor PostgreSQL
needs to recover semantics by parsing the existing T-SQL strings.

Evidence:

- Failing first: the case-a2 fixture test failed because the planner exposed no
  `copy_values` or typed value API. It now proves source identity, item-only
  default and exact agreement with the legacy MSSQL rendering.
- The alternate AlterAdd path has the same typed default and predicate proof.
- Shared engine and config-apply tests: 429 passed, no failures. The one ignored
  PostgreSQL live test still requires an explicitly selected disposable clone.
  The full engine set includes the retained native statement/schema fixtures
  and all 22 bootstrap tests. Missing local Coverage inputs were resolved by
  initializing the existing pinned fixture submodule; no fixture changed.
- Both crates pass all-target clippy with `-D warnings`. The new production
  module's policy scanner inventory is empty; every old baseline record remains.

This is the typed data-flow step of the existing-configuration planner. It does
not claim backend data migration or a complete `plan_change`: those still need
the shared admission/service transition, explicitly bound application facts and
an actual modify/apply/export/repeat cycle.
