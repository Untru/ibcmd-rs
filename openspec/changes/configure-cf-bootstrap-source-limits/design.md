## Decisions

Use the existing validated ReaderLimits with optional per-invocation overrides. Keep hard inventory bounds and source validation. The first pass retains at most the selected source byte budget plus indexing and parsing overhead. Release that inventory before the compiler reads the source. These budgets do not bound process memory or change the semantic model.

## Risks

Higher budgets require enough memory for the inventory. Check the byte totals before allocation and again on bounded reads to handle concurrent growth.
