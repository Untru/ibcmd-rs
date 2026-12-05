# Existing EDS graph: compile edited child descriptors

The [actual native existing-update controls](nested-eds-existing-change-red-20261203.md)
proved that a Table Field can be added to the existing configuration on both
profiles, while the prior client refused before staging its changed Table
descriptor. The same failure is reproduced without a running platform by
`cf_load::existing_external_table_fields_round_trip_through_the_compiled_edit`
on the checked-in native EDS matrix; exact baseline `7fda81b79` reports
`the compiler wrote no entry for the edited files` for the Table sidecar.
RED log SHA256 `b350db45d11edde9d4734cbd24add383ae24729597391ff20dd2bc8298ed2242`.

The existing patch-stage descriptor census now recognizes only the actual
schema-qualified ExternalDataSource → Table/Cube → DimensionTable paths,
not lookalike `Tables` folders or `Ext` assets. The offline compiled-edit
route delegates the selected external-source descriptors to their existing
typed base-free codec (which compiles complete inline member fields, not only
legacy header changes). Exact edited paths and parents of added/removed
descriptors bind the work; unrelated EDS siblings are not recompiled merely
because a root prefix was selected. Existing adopted-extension routing is
preserved. The strict output verification remains enabled.

Two permanent tests:

- Actual Table field addition, followed by a second type-length edit keeping
  the same member identity, both round-trip with the original base CF
  unchanged and every unrelated output file byte-identical.
- On both native-proven compact public fixture profiles (`bb31bffc`), edit
  inline Function, Table Field, Cube Resource, and DimensionTable Field type
  lengths in one operation. All four descriptor identities remain unchanged;
  the complete re-exported tree matches the edited XML outside
  ConfigDumpInfo.xml, and the original base CF is unchanged. PATH is empty.

Verification on the isolated branch against the exact public fixture pin:

- Schema descriptor path tests: 1/1, including malformed/foreign paths.
- Scoped selection test: 1/1, including unrelated EDS graph members and
  directly owned `Ext` assets.
- Complete `cargo test --locked -p ibcmd-rs --test cf_load --no-default-features -- --nocapture`:
  24 passed, 0 failed/ignored. Final log SHA256
  `e60cb11a7735d00c512a1349ab46715d803243098af2ae11f3e39f8ce7063808`.
- Schema clippy `--all-targets -- -D warnings` and physical-adapter policy
  guard pass, format and diff checks pass.

This fixes compile/stage of the edited descriptors; physical existing EDS
application (owner records, service registry/XDTO, recovery and SQL backends)
must still be implemented and measured against the exact native stage.
