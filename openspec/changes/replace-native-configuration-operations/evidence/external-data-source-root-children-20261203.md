# Nonempty ExternalDataSource root source compilation

The clean-room compact EDS source was imported and applied by the exact native
8.3.27.2214 and 8.5.1.1529 platforms, with one Table, one Cube and one inline
Function. Both native root descriptors inflate to the same complete 907-byte
record. The named collections occur in native order Cube, Function, Table;
the file children are UUID members, not inline descriptors. The Function
uses the shared typed attribute body and its own wrapper.

An independent synthetic File oracle added two inline functions without
connecting any external data source. One has a fixed-width string return
type and a nonempty expression; the other has a Boolean type and
`ReturnValue=false`. Native create/import/readback/apply/export succeeded on
both builds, using distinct temporary directories. The native expression
wrapper stores the same text twice, and the false return flag is zero. The
oracle receipt SHA-256 is
`3dadebc630452569868c093f41fb0a57d5baaa35d6e7a172424420c8fb7fd1e4`.

The source compiler admits the complete root shape by namespace and field,
binds named children to their exact file, kind, name and UUID in the
configuration index, and refuses unresolved or duplicate identities. The
inline Function body uses shared typed attribute encoding; its type
description is validated before this shared writer may interpret it. The
old empty-only XML API remains empty-only.

## Evidence

The failing-first test `nonempty_root_matches_both_native_collection_and_function_layouts`
failed against the earlier compiler with
`InvalidEnvelope("nonempty ExternalDataSource requires a child codec")`.
It compares the entire native brace shape with fresh synthetic identities,
not a locally generated golden record. A further test compares the complete
measured nonempty-expression and Boolean/false records. The rejection test
covers missing/unknown children, duplicate names/identity, malformed fields,
foreign namespaces, invalid qualifier text, and qualifier/type mismatch.

A descriptor probe compiled the original compact native-export XML and the
two-function native-export XML with the source code of commit
`05a3eb35036ce69dc522333cc28c106d843b7095` and compared the complete inflated
native descriptor, including the raw serialization. All four were
**byte-exact**; the probe executed no native process.

| Exact native build | Cohort | Decoded bytes | Native = own SHA-256 |
| --- | --- | ---: | --- |
| 8.3.27.2214, 8.5.1.1529 | Table + Cube + Function | 907 each | `35dc596c335e980b93f4509f9892fd976f0cb8f120aa402e53e51ada7368fddd` |
| 8.3.27.2214, 8.5.1.1529 | Two inline functions | 1221 each | `fcab415f5de903c8bb7f60c4cccb9ffe3d25f5d45976c9154d882edd11a2cdcf` |

Replay manifest SHA-256 `d34391ac690ac2fbc804564084c62eb221f4b88429a10ae0882b30914a247d63`.
Probe source SHA-256 `0cbbbbfe52f817ed81b046e82b5385a0a84917c7d2728509ffcd97602e1cefe3`;
binary SHA-256 `e527cec4e4b06213ab03d0f69650311fb6c21069632c77651fdddd1851c06d06`.
No application-derived descriptor, native tree or native binary is committed.

`cargo test --locked -p ibcmd-metadata-model external_data_source::tests`
passed all three root tests. The physical-adapter policy guard passed.
This evidence concerns the root compiler only; separately stored child
codecs, source graph dispatch and initial database service reconciliation
have their own acceptance measurements.
