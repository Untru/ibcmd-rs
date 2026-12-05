# Retained SessionParameter.Type and DocumentNumerator.NumberLength

Issue #817, exact 8.3.27.2214 and 8.5.1.1529 profiles.

## Independent reference and boundaries

The saved generated mixed-cohort reference receipt has SHA-256
`1e7885aca063e88f99a46a7dc48a8656e387c81aa3e0350b2fd241dbf5d3867b`.
The selected SessionParameter and DocumentNumerator have no external
metadata references, table allocations or service-cache dependencies outside
their root membership and registry entries in either saved cohort. The files
and native rows were only read as immutable historical evidence. There was
no new invocation of a platform source exporter or importer.

| Profile | Saved mixed cohort applied file SHA-256 | Saved row-census SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | `55b1bfe2908b949e1ebb36c7a6122cdcefa6865cfbe4f90b98cb6e2457956f0b` | `cdc7af07c77485636efd574215a1749996b1de0d4d16cc0e66e983ba794128be` |
| 8.5.1.1529 | `392f887fdad944a333a6abb31df8b11c468f1b4fce7411d49496ab33ed79c35b` | `e63a973fbdd2eed97ab171485a9b97d4d19639b35aa9d31334209b50e8202838` |

The retained transition proves every raw declared descriptor and both root
memberships, the unchanged ordered UUID-type-reference census, the exact
checker object/property inventory, absence of an allocated DBNames identity,
absence from published DBSchema, and the full sixteen-cache inventory. An
existing reference or a changed reference census is not proven neutral; a
referenced DocumentNumerator may need a real table/data migration. A changed
role, runtime, registration or extension state is not inferred from this proof.

## Executed tests

- Failing-first: `cargo test --locked -p ibcmd-config-apply --lib retained_session_parameter_and_numerator_bind_exact_leaf_and_service_preimages -- --nocapture` on the pre-change path refused the typed structural edit (`retained typed storage-neutral property must be admitted`).
- Same test after the change: 1 test passed, covering six directed transitions (each profile: session string length, numerator length, combined inverse). Complete ordinary packed cache bytes and DBNames are preserved; their inflated payloads agree with independently compiled target first-state plans. Schema and schema storage remain unchanged and the stage is empty.
- `cargo test --locked -p ibcmd-config-apply --lib retained_property_leaf_refuses_separate_service_and_allocation_dependencies -- --nocapture`: 1 passed; stale DBNames allocation, missing and extra SI cache, and an independent cache identity reference refuse both profiles.

These are planner and binder checks, not an assertion of live same-stage native parity. Exact live backend replay and reference-bearing transitions remain separate evidence items.
