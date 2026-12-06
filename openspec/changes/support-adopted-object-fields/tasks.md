# Tasks

- [ ] Inventory existing non-private evidence and identify a controlled native before-and-after witness for each supported platform and object layout without native source import or export.
- [ ] Add a clean-room coverage variant and combined configuration reproducing an owned field on an adopted object, with populated data and indexes; confirm the existing planner rejects it before writes.
- [ ] Capture and compare complete native schema, mappings, generation state, data, indexes and relevant dependencies; establish transaction, repeated-update and rollback behavior.
- [ ] Implement identity-based, fail-closed planning for only the evidenced additive transitions, preserving base fields, data, indexes and unrelated extension state.
- [ ] Test additions, existing data, same-name different-identity objects, concurrent updates, physical drift, unknown profiles, injected failures and rollback.
- [ ] Verify activation and fresh-session runtime behavior on disposable databases through ibcmd-rs, and exercise the actual exchange scenario.
- [ ] Run targeted tests, quality gates and project CI; document the exact coverage and remaining refusals.
