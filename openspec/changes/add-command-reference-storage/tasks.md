## 1. Storage boundary
- [x] 1.1 Audit resolved fields and document the projection boundary (#1469).
- [x] 1.2 Implement reversible storage codecs for pictures and command groups (#1469).
- [x] 1.3 Verify both platform lines, refusals and compatibility (#1469).

## Evidence

- Schema audit on fb2382605 via ResolvedSchema::resolve_cached for every
  ObjectKind and ProfileId. See design.md for the union by FieldId.
- `cargo test --locked -p ibcmd-ir --test command_storage -- --nocapture`
  exercises 22 pictures and 16 groups per combined archive on 8.3.27.2214
  and 8.5.1.1529 at fixture revision e8f9acadd3e3525812bcaa44693cd25e71905404.
- `cargo test --locked -p ibcmd-ir` includes the .si suite.
  `cargo test --locked -p ibcmd-metadata-model --test command_group_clean --test common_command_revisions --test subsystems_integrations_clean`
  checks compatibility including existing command XML and EDT projections.
