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

## Compact native-preimage File replay

`tools/replay-existing-registry-leaves.py --matrix physical-templates` uses
the immutable `initial-templates-extended-64befd67c9` controls (manifest
SHA-256 `764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1`).
The native applied images are about 3.8 MiB and already include Catalog and
Document attributes, tabular sections and managed forms, as well as unrelated
root resources. The script verifies frozen inputs and source digests before
and after using disposable copies, then adds exactly two owner references,
two uniquely identified Template descriptors and their respective bodies.
It performs the reverse operation and no-stage repeats from the original
own export. No native executable or external DB backend participates.

Sealed iter build:

- Commit: `b273731c3e36728cbfc00ddf3b50c97459907ef8` (`dirty=false`).
- Binary SHA-256: `0474d2322e0460150e12dcef2fb69390baa30df8085e17a99a6a00b5345b90f2`.
- Reader SHA-256: `7a938692f43a2ce70165e28e81818c0eb753901ac433fefb56490615f6c6fe0b`.
- Replay driver SHA-256: `f550f670eb9d04e74c3c654dde57c44fe0abbc81946d5d2850ff6a113cb72305`.
- Completed receipt: `own-physical-templates-registry-matrix-900f4d7c70e545e58853bf13abef4579/manifest.json`,
  SHA-256 `aeb141d514f7e4acf450dd65ef4fe2d50e51a8654ac7442d31297482b292f138`.

| Exact profile | Own commands | Forward/reverse XML | 71 non-service table definitions/data | HelpProps | Inverse inflated registry | Inverse compressed registry |
| --- | ---: | --- | --- | --- | --- | --- |
| 8.3.27.2214 | 12/12 | exact | exact | exact | exact | differs |
| 8.5.1.1529 | 12/12 | exact | exact | exact | exact | differs |

Both cycles consumed the stage, and subsequent no-stage apply preserved the
complete applied image byte-for-byte in both directions. **Logical 2/2;
strict 0/2** because the re-compressed registry differs from the original
native compression, consistently with the earlier retained Report control.
The native forward after-state has not been measured on this same edit, so
do not represent this own reverse replay as native same-stage parity.

The broader #817 acceptance remains open: the other physical owner classes,
simultaneous unrelated schema/security/runtime changes, native same-stage
comparisons for these exact profiles, and live transactions in SQL Server
and PostgreSQL. Test fixture publication is not general configuration parity.
