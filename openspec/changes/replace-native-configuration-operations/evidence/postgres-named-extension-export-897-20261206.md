# Named PostgreSQL active extension XML export — #897

Exact integration base `56cf0dd9c83ede63e758e67cb9f2752584a52e25`.
Recover the protected named export design from `6b8a541e4`, selected-root
scope `140fa9417`, base identity correction `f4dad08d8`, and publication
custody `f17e59c2c`, with the later custody refinements from `3932bba8c` and
`2bede55b0`. Do not restore the older separate transaction or bounded image
builder: the active CFE route already certifies the selected registry and
reachable packed CAS under one held reader.

The actual failing-first command, on the unchanged base production route:

```text
cargo test --locked -p ibcmd-rs --lib dropin::extension_save::sql::tests::postgres_named_extension_exports_complete_saved_cfe_tree --no-default-features
```

RED: 0/1, `the export of extensions from PostgreSQL is not supported yet`.
The synthetic wire fixture had successfully decoded the existing public
saved CFE. GREEN: the same route returns the complete named source result.

The existing clean-room `tests/fixtures/external/test_extension/input.cfe`
supplies exact packed logical bodies; a measured-profile synthetic CAS
manifest uses 80327 or 80501. The same wire transaction returns an independent
small main configuration compiled from the pinned empty XML scaffold of
each platform, with an actual adopted-language descriptor and exact versions
inventory. Both packed main and CAS bodies are physically multipart. Four
positive cycles (both dialects, explicit or inferred, absent nested output
or existing identified empty output) compare **every file and its exact
bytes**, including ConfigDumpInfo, with the pre-existing native
`external/test_extension/expected` / `external/v85_extension/test_extension`
source trees. No expectations were regenerated.

The protected reader checks the ordinary relation OIDs, full physical
header count/part census, selected payload receipt and version inventory,
closed base descriptor graph, and exact active CAS digest. It derives the
base index from the captured base's own dialect, then requires confirmed
transaction completion before rendering. The Source decoder validates
complete compressed bodies without importing the older compatibility
quotas. Only the named active local route is admitted.

Publication reuses the exact directory-identity custody design, a complete
conversion report and the entire staged directory/file inventory with
streamed SHA-256 witnesses. It rechecks that witness before exclusive
publication. A known empty destination is moved and bound before replacement;
unknown replacements are preserved, and a blocked postcommit backup
cleanup is explicitly a warning rather than a pretend rollback.

Local regression checks:

- `cargo test --locked -p ibcmd-rs --lib dropin::extension_save --no-default-features`: 8/8. Includes both backend CFE save controls and the named PostgreSQL positive/refusal tests; refusal exercises prepared stage, truncated CAS, replaced OID, failed commit, incomplete base header and payload, malformed base graph, and invalid base SELECT completion.
- `cargo test --locked -p ibcmd-rs --lib dropin::extension_output --no-default-features`: 3/3 on Windows (the additional link-specific Unix tests remain for Linux CI).
- `cargo test --locked -p ibcmd-rs --lib dropin::postgres_extension_export --no-default-features`: 1/1, equal-length staged-content drift refusal before publication.
- `cargo test --locked -p ibcmd-rs --lib dropin::extension_query --no-default-features`: 2/2.
- `cargo test --locked -p ibcmd-rs --lib infobase::tests --no-default-features`: 29/29.
- `cargo test --locked -p ibcmd-rs --test integration file_extension_export:: --no-default-features`: 16/16, existing File active/prepared export, save and refusal behavior unchanged.
- `cargo clippy --locked -p ibcmd-dump --lib -- -D warnings`: passed.
- Strict OpenSpec and physical-adapter policy guard passed. The scanner shows zero added fingerprints in previously scoped files and zero fingerprints in the new base reader. Only its empty membership record is appended; all 373 earlier baseline records are unchanged.

Live PostgreSQL, prepared extensions and all-extension bundle publication
remain separate. Existing File and MSSQL named export semantics are not
changed. No installed native platform tool or real SQL server was run.
