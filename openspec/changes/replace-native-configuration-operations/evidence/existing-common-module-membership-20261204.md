# Existing CommonModule: optional body, descriptor and registry membership

The generated public-fixture test
`file_infobase::existing_file_common_module_lifecycle_on_both_exact_profiles`
first failed on the import/applied-generation transition with the actual
`S1: the conservative gate refuses descriptors, the restructuring check
names no change in them`. The staged file remained byte-identical.
The shared ordinary root-leaf proof now binds the CommonModule descriptor,
its schema-selected module route, complete raw DEFLATE/module container
framing, physical/version census and first/last class membership.
No module payload is rewritten by publication.

## Generated regressions

- File CLI: eight directed transitions per exact runtime (8.3.27.2214 and
  8.5.1.1529), including first/last module, optional body removal and
  restoration, and ClientManagedApplication change. Exact XML except
  ConfigDumpInfo, physical non-service table definitions/data, inflated
  registry, empty ConfigSave and no-stage bytewise repeats all passed.
- `common_module_lifecycle_binds_sql_and_shared_postgres_publication`:
  sixteen directed plans across both profiles. MSSQL's locked input
  binding and the shared portable plan agree on the exact resource and
  membership transition, unrelated Catalog, and unchanged schema.
- `a_new_common_module_body_must_have_complete_framing`: truncated body
  refused by the shared check and SQL proof before publication.
- `cargo xtask check`: 37/37 steps; the full enabled root integration
  suite reported 599 passed, 0 failed, 3 pre-existing ignored. Strict
  OpenSpec validation also passed. No CI or baseline requirement changed.

## Actual native-created compact File preimages

The exact `initial-templates-extended-64befd67c9` control manifest
SHA-256 is `764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1`.
Both applied controls include the same two authored CommonModules; the
selected module has no source references outside its own descriptor and
Configuration. The driver validates the frozen applied database, source
inventory and independent physical snapshot before every disposable copy.

The sealed candidate commit is `6618c4ce5c3dd6648480c208e18146aa1ae708c1`,
dirty=false, executable SHA-256
`d841b40f205395139121e397b8e55c7b24b944295443076cf77938afab87235d`.
Independent reader SHA-256
`7a938692f43a2ce70165e28e81818c0eb753901ac433fefb56490615f6c6fe0b`.
Replay driver SHA-256
`6758bc8bc08a293ef66dcc2b85f4ae7d2fce06e203dd20867932c312e3f2f72c`.
Use `tools/replay-existing-registry-leaves.py --matrix modules --controls
<frozen-control> --execute` with the explicit candidate/reader hashes.
The candidate's PATH/discovery environment excludes the native platform.

Receipt `own-modules-registry-matrix-ad0da889c54a4edda9ff16f65711344b/manifest.json`,
SHA-256 `3f922efd9af07768fe85553b14a6370af30e9e0b819a2e2999b8e21235dbc17c`.
All 72 commands succeeded, across body removal/restoration, member
removal/restoration, and a descriptor property change/reversion on each
runtime. All six cases retained identical non-service data/schema and
forward/reverse source trees (apart from ConfigDumpInfo), an empty stage,
and an identical no-stage repeat. Every reverse inflated registry payload
matched. Four cases also matched the exact compressed registry; both
membership cases differed only in compressed spelling, so strict remains
4/6 and logical 6/6. The earlier receipt
`23e52dabe80aa19518e89f9665d3175694df3794eb449bf23f051e68f6fac1dd`
wrongly presented the absent native-export folder as a difference list;
the corrected measurement explicitly marks native export unavailable.
Authored input vs canonical readback module-descriptor changes are
recorded separately (two on 27, one on 1529), not counted as native
parity observations.

This proves ordinary File execution and backend planning, not a full
same-stage native comparison or live PostgreSQL/MSSQL lifecycle acceptance.
Other metadata families and combined stages remain open under #817.
