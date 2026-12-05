# First publication: nested external data sources

The descriptor codecs preserve the measured root collections, inline functions,
table/cube/dimension-table child identities and child property layouts. An EDS
dimension table owns two native-generated hidden field IDs that have no XML
identity. Both exact platform builds generate fresh, distinct v4 pairs on a
whole XML import, including an unchanged repeat and a comment-only import.
The initial publication proof binds the existing stored pair, verifies the
whole reconstructed descriptor, rejects collisions with the declared and
generated identities of every other owner, and does not normalize unrelated
fields. It does not connect to an external data source.

The shared first-publication planner now derives the complete graph from
verified descriptors. Native numbering assigns virtual EDBT relations before
physical metadata tables: within each external source, ordinary tables precede
cubes, and each cube's dimension tables precede that cube. The registry and
NamesTables retain their measured owner order rather than allocation order.
TypeIndex includes the native category/slot order; TypeSets remains unchanged
for these EDS objects. XDTO includes the measured primitive, nullable, UUID,
object/reference, record and OLAP properties. No EDBT is a physical database
table; `_ExtDataSrcPrms` is the ordinary measured physical support relation.
`Files` receives the complete per-source virtual schema and owner vector.

## Frozen native-reference replay

Both target builds (8.3.27.2214, 8.5.1.1529) were measured using compact,
clean-room configurations only. The replay probe for `cd88f2d1d41f6e77c4695fb5e1f25db70b99d194`
consumes the row snapshots directly, without a platform or a live database.
It compares each of the sixteen inflated service caches, inflated DBNames,
the exact serialized DBSchema, and the complete EDB Files inventory, including
each inflated owner row and the raw generation vector.

| Reference type | 2214 | 1529 | Difference count |
| --- | ---: | ---: | ---: |
| Real native staged and applied pair | 7/7 | 7/7 | 0 |
| Canonical native applied rows reassembled as initial stage | 5/5 | 5/5 | 0 |
| Total | 12/12 | 12/12 | 0 |

The real staged pairs include the combined compact graph, Table ObjectData,
Table NonobjectData, resource-only Cube, Cube with DimensionTable, multiple
EDS roots, and EDS alongside ordinary Catalog/Document. The separately
reassembled inputs include primitive columns, Binary/UUID, two key-field
orders and a hierarchical OLAP source. The latter are a planner-only proof
using canonical native rows and an ordinary native empty preimage, not an
additional observed native staging history. Native normalized multi-key
ObjectData to NonobjectData. The source writer's separate proof also covers
the zero-key normalization. Composite columns failed in the native control.

The final probe compared 482 payloads, including the fifty EDB Files rows and
vectors. All 482 match byte-for-byte after the stated service-row inflation;
the complete row-name sets also match. Raw database compression headers,
runtime identities, physical write installation and recovery are not implied
by this planner proof; the backend CLI verification is separate.

| Frozen reference/evidence | SHA-256 of receipt |
| --- | --- |
| Native compact graph cache classification | `a3d351d5e3d3eb31e1afd3f44609529ccf034be4b9e310674715c6003e6e5656` |
| Native variants, 12 actual stage/apply pairs | `1f5941e444ab1933c726d6f5a6272a4e67c43aa58431829b68e8e4867e8057dc` |
| Primitive and binary/UUID native controls | `e7d843f39a576e0f2514aece05bd632645c0c6771653d73ce0a32d43c51e5e1f` |
| Additional key/OLAP native shapes | `22e61243a7741347d36ac2592292b775020ef7088919745c01380ab3d44cabff` |
| Hidden dimension identity lifecycle | `6c991b39273673da609a531788c3ddb3a9b2c816a1aeb93fc66cf0d0a18ec637` |
| Full 24-case planner replay manifest | `a30eb9e7aa05ae7ba11d3e7291a1e3991ebebf99e4f956422b18e631a333c818` |
| Planner probe executable | `9012e48417e7da61b22998ed0aac73eea3bbc08ff0206269e7bb2cb0f07572d1` |

The manifest binds every staged and applied snapshot, the probe source and
binary, and each comparison document. Raw native artifacts stay outside the
repository; no typical-configuration metadata or private database is used
as a committed fixture.

## Permanent regression and scope

`generated_types::initial_external_source_inline_function_enters_complete_native_registry`
first failed with `generated type owner has unrepresented children` on the
previous implementation. Both this case and
`generated_types::initial_nested_external_source_matches_native_virtual_relations_and_cache_shapes`
now pass. The latter exercises both profiles and checks virtual names,
physical relation allocation, native service shapes, and refused unknown
assets. The full bootstrap run passed 200/200 tests at the hardened planner
revision and again at schema-policy refactor `49221738a85e586fed7a3d7100cc395aed7fea02`.
`cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-schema --all-targets -- -D warnings`
passed at the latter revision. The measured class, type-index vocabulary and
XDTO service rules are schema-owned; the physical-adapter policy guard passed
with no new permitted literal occurrences.

Unsupported EDS service shapes (nonempty custom queries/related forms,
unmeasured isolation, unsupported column reference or compound types and
unmeasured property flags) still fail before publication. The planner does
not claim an existing populated EDS structural migration or external data
connection based on the first-publication reference alone.
