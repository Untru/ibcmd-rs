# Existing source descriptor identity moves — 2026-12-03

Scope: ordinary main Configuration source compilation and File stage intake,
not the existing registry/security transition or a live SQL apply proof.
The permanent `corpus-role-object-rights` clean-room variant supplies the
8.3.27.2214 and 8.5.1.1150 source trees; candidate execution uses the exact
8.3.27.2214 and 8.5.1.1529 profiles, respectively. No platform executable
is available on the candidate PATH.

## Failing-first witnesses

- `85840f324`: the public File/CF regression fails strict source readback:
  `the loaded file does not export back to the edited tree ... Configuration.xml, Roles/CovRoleRenamed.xml, Roles/CovRoleRenamed/Ext/Rights.xml`.
  A rename with the retained UUID wrongly removed the original owner's rows.
- After fixing the identity reconciliation, the same regression extended to
  simultaneous `setForNewObjects=false` → `true` stopped on the single
  `Roles/CovRoleRenamed/Ext/Rights.xml` readback difference. The stored
  explicit grants must not be discarded to fix the XML comparison.

## Measured rule and implementation

The existing native exporter in `ibcmd-dump` (`role_rights_for_xml`) records
95,124 printed top-level rights and 274,936 reverse checks against the
ERP corpus: an unrestricted top-level right renders exactly when its value
differs from the role default; no counterexamples. Reuse that schema rule
in the strict expected-source projection for an unrestricted object with a
resolved, unique identity and known unique right UUIDs. The actual exported
XML is unmodified and the raw writer preserves the authored grants. Source
census verification captures the declared root, owning Role and required
top-level descriptors by hash; no uncensused or drifted source target may
satisfy the projection.

The reconciler maps original paths and physical keys to the new directory
only for a one-to-one same-family retained UUID. Its unchanged-file digest
uses the full base export or verified base-bound index. The original tree
diff continues to govern strict readback and index refresh.

## Reproduction results

From the candidate working tree, with Rust 1.95.0, disposable test scratch:

```text
cargo test --locked -p ibcmd-metadata-blob --lib role_rights_writer::tests
cargo test --locked -p ibcmd-rs --lib --no-default-features mssql::stage_guard::tests::native_role
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::existing_role_rename_retains_the_owner_and_unchanged_rights_in_source_stage
pwsh -NoProfile -File tools/validate-physical-adapter-policy.ps1
npx --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive
```

- 7/7 Role writer tests, and 2/2 selected stage guard tests; both profiles,
  including the exact dependent-denial path, full default-equal projection,
  unknown/unbound/changed descriptors, wrong values and unmeasured content.
- 1/1 actual public CLI integration test (5.03s), exercising each profile:
  first native-free File publication, then full and indexed CF rename with
  stable physical key inventory, exact unchanged packed Rights and
  versions, correct new source name and index paths, strict readback and
  unchanged base CF. Indexed rename plus flag edit preserves both explicit
  true-valued right UUIDs in the inflated body and exports their omission
  under the new default. Both variants import through the actual File route
  with unchanged active `CONFIG`, unrelated parameter/file rows, and all
  other table rows. Duplicate identity refusal leaves the previously
  prepared stage and backup byte-identical.
- Physical adapter policy passed without a baseline update; format,
  `git diff --check` and strict OpenSpec passed.
- Full `cargo xtask check --keep-going` at `b27a5cf53`: 36/36 checks
  passed, including 592/592 integrated tests with 3 established ignored
  cases. The commit is published in the existing draft PR.

This proves source → CF → source and File pending publication for these
scenarios; it does not prove native-equivalent active role membership or
assigned-user lifecycle behavior. The structural oracle matrix, actual
existing live PG/MSSQL publication and other required families remain open.
