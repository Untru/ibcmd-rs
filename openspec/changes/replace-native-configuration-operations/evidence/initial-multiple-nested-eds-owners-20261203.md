# Multiple nested external-source owners, first publication

The generated, compact twelve-root EDS configuration is retained by the
fixture submodule at `bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`. The
native File first-publication oracle independently exercised the same
configuration on 8.3.27.2214 and 8.5.1.1529. The original XML recipe and
native CF from the oracle's completed second export were each loaded into
an own-created File infobase (four runs).

The sealed `e29383bae3a7a73f6902aa3a65d0682fd4204efc` binary
(SHA-256 `e01741feca64b650cda904519783683911f3f2a064a1840fa11f832c6299de42`)
successfully imported and applied all four. The full CF-route source trees
matched 30/30 files; the original-XML route differed only in independently
assigned `ConfigDumpInfo.xml` versions. Repeated apply/export left all
four File database hashes unchanged. Nevertheless, only 1/12 inflated EDB
owner streams and 14/17 checked logical DBNames/SI records matched the
native oracle. DBSchema matched. This is not full service-state parity.

Retained run index SHA-256:
`98da4b670f83bd6923196d4c07de962705b5c54946a22731d3ca4f0083d1050c`.
Export/repeat diagnostic index SHA-256:
`aa9e10e5310c9f636826f4c25784d020761af66b4983f655b69856e32dfd8b00`.

## Independently measured allocation/order

On both profiles native allocation of new EDBT names visits external-source
root UUIDs in ascending canonical UUID order, independently of the root
declaration order. Each owner allocates its declared tables, and a cube's
dimension tables precede that cube in the number range. The NamesTables
cache preserves the source declaration order; only the allocated numbers
change. XDTO uses separate declaration-order phases: all Table groups, all
DimensionTable Ref/Object groups, then all Cube record groups.

The first test failed before correcting either order; 14 payloads disagreed
on 27 (the initial test also used an incomplete empty DBNames preimage and
had one transcribed digest typo, corrected from the retained native rows,
not from candidate output). Red log SHA-256:
`73d4e60e429d9cfd214dd0148292d93d4992e883ba931c35e53868786c023bf1`.
The permanent test loads the exact public CF descriptor graph on both
profiles, uses the 52 measured core names, and compares complete inflated
DBNames, NamesTables, XDTO and all 12 EDB streams to independent native
SHA-256 fingerprints. The corrected root-UUID allocation and XDTO phases
pass on both profiles. No changed expected output was derived from the
candidate; no named fixture-specific rule was added.

`cargo test --locked -p ibcmd-restructure-engine --test bootstrap
initial_multiple_nested_eds_owners_match_native_virtual_names_and_xdto_order`
passes; the complete bootstrap suite passes **201/201**. Engine all-target
Clippy (`-D warnings`) and the physical adapter policy guard pass.

## Corrected sealed File replay

Integrated executable `0cd8e36a546be24182cbe14752ee903eeebc46fd`,
embedded `dirty=false`, SHA-256
`e96ca15fef4767cb51f465d71723176baf0fcc642748b514001aeceabd1358ed`.
No native executable is available to the candidate environment. All four
own create → import/load → apply → export → repeat apply/export cases are
successful against the previously frozen independent File oracle:

| Profile | Input | DBNames/SI | EDB owners | Export |
| --- | --- | ---: | ---: | --- |
| 8.3.27.2214 | original XML | 17/17 | 12/12 | 29/30 exact; independent version IDs only |
| 8.3.27.2214 | saved native CF | 17/17 | 12/12 | 30/30 byte exact |
| 8.5.1.1529 | original XML | 17/17 | 12/12 | 29/30 exact; independent version IDs only |
| 8.5.1.1529 | saved native CF | 17/17 | 12/12 | 30/30 byte exact |

DBSchema and complete EDB owner-vector identities match all four cases;
the vector generation binds the actual configuration. XML versions are
compared after replacing only each independently assigned 40-hex
`configVersion` value. Repeated apply/export retains the exact database
state and exact exported source in every case. The source and oracle inputs
are unchanged. Immutable run index SHA-256:
`88d364ffcf6d2feb2e8398913733a4d4694bd615b284edfee7865252c10cc742`.

The PostgreSQL/MSSQL first-publication replay for this expanded twelve-root
fixture and existing-state mutations remain separate requirements. No SQL
physical parity is asserted here.
