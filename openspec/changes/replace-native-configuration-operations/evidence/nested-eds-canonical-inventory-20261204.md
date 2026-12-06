# Canonical source ownership of nested ExternalDataSource objects

The host XML/EDT bridge had a separate failure behind the pinned vendor
preflight refusal: the existing source envelope treated bare Cube and
DimensionTable declarations differently. Cube's declared DimensionTable
was decoded as an inline child requiring a UUID, and the host inventory
only linked standalone Table paths. Even a declared missing Table was
accepted with an incomplete canonical ownership graph.

## Failing-first and correction

The following tests were run before the implementation:

- `cargo test --locked -p ibcmd-xml --lib
  source_envelopes_preserve_exact_sibling_reference_kinds_without_weakening_generic_decode`
  — RED, `Missing("uuid")` for Cube/DimensionTable.
- `cargo test --locked -p ibcmd-edt --lib external_graph_inventory`
  — RED on the complete native XML fixture at
  `ExternalDataSources/CovNestedEDS_CubeDimension/Cubes/CovCube.xml`,
  `canonical metadata bridge: Missing("uuid")`; the negative regression
  also failed because the missing Table was not rejected.

The source-only decoder now uses the schema-owned standalone child
relationships. The ordinary metadata envelope remains strict about UUIDs.
The existing typed namespace resolver binds the descriptor's actual
metadata kind, local Name and exact schema-owned path. Canonical inventory
requires a complete declaration/file bijection for all separately stored
Table, Cube and DimensionTable objects, binds their owner UUIDs, and
retains inline members independently. Ordinary generic source ownership
and asset accounting remain unchanged. A foreign-namespace lookalike,
invalid path/chain, nonmetadata XML at a descriptor path, duplicated or
missing declaration, wrong local name or kind, and embedded substitution
are refused rather than represented as an arbitrary asset or orphan.

## Measured fixture

The regression uses the existing clean-room
`corpus-nested-external-data-source/native` in the pinned public
`1c-fixtures` revision `bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`.
No fixture or baseline was regenerated.

| Exact profile | EDS roots | Tables | Cubes | DimensionTables |
| --- | ---: | ---: | ---: | ---: |
| 8.3.27.2214 | 12 | 8 | 4 | 3 |
| 8.5.1.1529 | 12 | 8 | 4 | 3 |

Both profiles' bounded memory and source-operation disk inventories
construct the same canonical UUID/kind/owner/asset-count map. The test binds
every standalone child to the actual parent UUID and verifies that
dimension and resource metadata remain inline. The generated malformed
graph cases exercise path, namespace, count, ownership and identity
rejection without publishing a conversion.

## Verification

- Both formerly red targeted tests passed, including the two exact native
  Coverage source inventories and all malformed-graph controls.
- `cargo test --locked -p ibcmd-xml -p ibcmd-edt` completed successfully
  before centralizing the standalone relationship table in ibcmd-schema.
  Existing opt-in F-lab/private-source tests were not activated.
- After centralization, the schema descriptor-path test (1/1), XML
  source-envelope test (1/1), and EDT external-graph tests (2/2) passed.
- `cargo clippy --locked -p ibcmd-schema -p ibcmd-xml -p ibcmd-edt
  --all-targets -- -D warnings` passed. Strict OpenSpec and physical
  policy validation passed without changing the baseline.

The actual typed Designer/EDT vendor bridge still requires the independent
installed EDT writer witness and the exact maintainer-approved adaptation
described in [nested EDS writer scope](nested-eds-edt-writer-scope-20261203.md).
No vendor files were changed, no native process was launched, and this
host inventory proof is not a full EDT roundtrip or #817 closure.
