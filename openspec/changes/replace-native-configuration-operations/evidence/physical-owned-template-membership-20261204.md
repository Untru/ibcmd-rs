# Physical-owned Template membership on exact File profiles

Issue #817. Extend the previously measured Report/DataProcessor owned-resource
projection to Catalog and Document. The retained native MSSQL observations in
[`docs/apply/own-apply.md`](../../../../docs/apply/own-apply.md) identify the
owned Template registry class and its non-table-changing publication; this is
not a new live SQL measurement.

## Admission and red regressions

The generated clean-room configuration has a Catalog and Document, each with
a separately stored `Template` member. The Catalog template uses TextDocument
and the Document template uses BinaryData. Use the existing public Coverage
owner scaffolds, not application source fragments.

Both new integration tests failed before changing production code:

- First apply: `ConfigSave holds unlisted descriptor` (the separately stored
  template was not accounted for by the first-publication graph).
- Existing apply: `shared S1 admission refused` (the old conservative gate
  did not have an exact registry membership plan for the physical owner).

The shared owner graph now enumerates the typed Template collection, binds
the complete descriptor AST and exact owner, decodes the resource and
consumes only its accounted-for member count. It publishes the ordered
registry with ordinary Template flags. Existing publication checks the
unchanged physical owner properties and remaining member collections and
validates every added, removed and retained row. The structural table plan
is unchanged; ordinary Catalog/Document Template membership has no Report
main-schema reference and must leave HelpProps unchanged.

## Reproducible tests

```text
cargo test --locked -p ibcmd-rs --test integration physical_owned_templates_on_both_exact_profiles --no-default-features -- --nocapture
cargo test --locked -p ibcmd-config-apply physical_owned_template_membership_binds_sql_and_portable_service_effects -- --nocapture
cargo test --locked -p ibcmd-config-apply --lib
cargo test --locked -p ibcmd-restructure-engine
cargo clippy --locked -p ibcmd-config-apply -p ibcmd-restructure-engine --all-targets -- -D warnings
```

- Both File CLI tests passed on 8.3.27.2214 and 8.5.1.1529. They first publish
  the descriptors, add/remove the optional bodies and add/remove the members
  in both directions; compare the exported file tree, active registry and
  HelpProps, all unrelated physical table definitions/data, and a no-stage
  repeat. Platform discovery and executable lookup are disabled.
- Twelve directed SQL-plan transitions passed (six per profile: absent,
  descriptor only, descriptor and body). The SQL Server binding and portable
  PostgreSQL planner agree with first-publication registry and HelpProps;
  verify the physical schema, added/removed row census, stale row digest and
  stale HelpProps rejection. The actual SQL candidate selector reads the
  selected staged and active rows from an in-memory SQL client and identifies
  every case. No actual SQL server execution is claimed.
- The complete config-apply library harness passed: 358 passed, 0 failed,
  15 ignored, including rejection of the incomplete newly introduced body.
- The restructure-engine test harnesses and both crates' all-target Clippy
  passed; strict OpenSpec validation and the physical-adapter policy passed
  without baseline changes.

The broader #817 acceptance remains open: the other physical owner classes,
simultaneous unrelated schema/security/runtime changes, native same-stage
comparisons for these exact profiles, and live transactions in SQL Server
and PostgreSQL. Test fixture publication is not general configuration parity.
