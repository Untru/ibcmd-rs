# Standalone CFE configuration identity

A complete packed graph must identify the Configuration row using its own
outer UUID, not just the row name selected by `configinfo`. The retained
`tests/fixtures/native-evidence/extension-empty/rows` witness used by the
existing 8.3.27 and 8.5.1 export regression distinguishes the outer
Configuration UUID from the internal adopted properties header's module-group
UUID. The two identities are not interchangeable.

The graph-only first-install diagnostic and ordinary standalone CFE exporter
now share this check. It reuses the existing Configuration envelope parser's
identity extraction, without requiring a particular inner section layout,
altering any packed payload or interpreting opaque material. The comparison
preserves UUID case normalization. Neither graph validation nor the strict
source comparison permits first SQL publication.

## Verification

Base: `7c6730381075579f406e30b812a47c5ba4230259`.
Pinned fixture checkout: `e059932b527bc6e7e3f33916a30c225039076588`.

- `cargo test --locked --offline -p ibcmd-dump --lib cfe_root_descriptor_must_match_manifest_configuration_identity`
  failed before the fix (`called Result::unwrap_err() on an Ok value`). A
  different expected UUID did not invalidate the existing packed row.
- `cargo test --locked --offline -p ibcmd-dump --lib mssql_dump::extension::tests::`
  after the fix: 12 passed, 0 failed. The unchanged retained row accepts its
  outer UUID, refuses both an unrelated row identity and the module-group
  UUID, and still exports to the exact retained trees on both XML profiles.
- `cargo test --locked --offline -p ibcmd-rs --lib first_install --no-default-features`
  after the fix: 3 passed, 0 failed. The strict source compiler and the
  public diagnostic still report first publication as unadmitted.
- Physical-adapter policy guard: passed, no baseline adjustments.

Only existing immutable fixtures and offline tests were used. No native
tools, live SQL, registry mutations, credential changes or first-install
writer were exercised. All test scratch directories were empty at cleanup.
The observed first registry/service lifecycle and exact mutation profile
requirements remain open; this correction does not establish them or the
full #840 acceptance. Full repository CI and independent review are separate
release gates.
