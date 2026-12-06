# Retained Role Rights-only dispatch (#817, 2026-12-04)

The own-only compact MSSQL 8.5.1.1529 matrix on clean candidate
`c05708d6714bbc826a99cc52fc42188c53a69921` (SHA-256
`4adf5ac096b5fd4d0136d32d68b79a0cebf69f3efab863a3470e9256d440fff4`)
reproduced a distinct rights-only refusal. Adding a Role with Rights/default,
removing it, renaming it, and removing the default reference all completed
their forward, repeat and inverse own-only cycles. A retained Rights edit
without a descriptor change instead reached the Help planner and was refused
as an unmeasured `.0` row. The immutable pre/post complete SQL census proved
no database mutation. All disposable databases were dropped and their absence
verified. Receipts:

- `own-retained-registry-sql-6972ccbff14f43718509f720718b8673/manifest.json`,
  SHA-256 `88913046535db2e37ae93b3ac18951906e38af840a8fe748cad98786e72047c1`.
- `own-retained-registry-sql-8c1688bf3ef64e728c807c04279ab36b/manifest.json`,
  SHA-256 `e0237c2e54f2a41ff20d35d54bda7865b3fb6a3532da418469aa4d6b689d6507`.

The fix selects the same fully bound optional root-leaf proof for a changed
Rights body whose owner is actually a declared Role. The schema-owned suffix
alone does not select that route: unrelated modules and forms use a suffix
with the same spelling. The shared and SQL planners require the exact
retained Role graph/body/version proof. The existing locked, empty security
census is still mandatory; no user or authentication record is written.
The same guard rejects missing or occupied security facts. Unchanged
registry/header/physical schema is preserved.

`cargo test --locked -p ibcmd-config-apply --lib retained_role_rights_body_selects_locked_optional_leaf_proof --no-default-features`
passes for both bootstrap profiles within one permanent generated test. It
checks SQL route selection, complete proof, no inventory changes, exact
unchanged registry, stale digest refusal, missing/occupied security facts
refusals, and successful shared publication with the empty census. Actual
fixed sealed SQL replay is a separate pending functional acceptance check.
No native source operation was invoked. Assigned-user and unmeasured SQL
profile semantics remain outside this evidence.
