# Ordinary existing publication: complete service-information epoch

The sixteen typed `.si` service classes have a shared native epoch. Their
payloads may remain identical, but after a nonempty ordinary publication all
sixteen versions are fresh, distinct and disjoint from the previous epoch.
Their Creation and Modified headers are renewed; `siVersions` preserves its
Creation and renews Modified. Empty ConfigSave repeat is a no-op. The raw
version map is BOM brace text, not a deflated `.si` payload.

## Native references and regression

Independent native File and MSSQL Help references contain complete raw
physical rows before and after publication. All ten File nonempty
same-source/help/display/language-page/removal phases (both exact builds)
and six SQL Server selected Help/display phases show this relation. Some
native writes span two clock seconds; the requirement is the new epoch and
correct per-row headers, not equality to the oracle's generated timestamps.
Native PostgreSQL was measured independently on the same tiny generated
two-Catalog/Document/two-Language Help fixture; exact profile, native source
and full stage backup hashes were checked. Both native PostgreSQL references
publish and repeat exactly, including all sixteen renewed physical headers.

| Native reference | Receipt SHA-256 |
| --- | --- |
| File 2214 selected | `cdce5eaeb9c32b0b1d0a52717b31ad47035795b0e920a3b01246542f29a6218b` |
| File 1529 selected | `9ea47390b689d307ec9fa56d73cf378efac7b6b8ebee89f25c4bf95bddf5939b` |
| File 2214 full | `3d96540cc168bd30714e9b85a629d747598368c376dc6107fbdcb087b6beb583` |
| File 1529 full | `53b7c1b6941446e7d1eabe9bed00486700f435143491de7cf9c9a97986258c87` |
| MSSQL 2214 selected | `f3e5e54ba860c675ba82c74af50cae2a3d33a0f352b8f452ea6fc806f9dfa8e3` |
| MSSQL 1529 selected | `f3fb1afffaae8db211abb9ac8824459b25644861652b56d35cd9ca9ade11c5a7` |
| PostgreSQL 2214 selected | `97fbc55e03600889e34aad3892c575748418521504360b4198aee5560fb5fe69` |
| PostgreSQL 1529 selected | `494b07e4719188b657bb8164adbc70205e6aa72a6273812276c3a5a56003b6d1` |

RED: the prior clean executable `7dbb5ad8421ccfeebee48606d9d486fd9492a4a2`
restores the complete 2214 PostgreSQL stage exactly and publishes all 17
known service payloads, all six master Help streams, CONFIG and DBSchema
without differences. However only 1/16 service GUIDs and physical headers
change. Its native-free receipt SHA-256 is
`677d7ffc7310e25447f37cae3ca31fde960f39a8edcef871eb856af8557cc233`.

## Shared implementation

The complete raw map parser uses the existing schema-owned `CACHE_ORDER`
inventory. Unknown or duplicate names, missing classes, nil/duplicate GUIDs,
incorrect count, noncanonical GUID tokens and trailing data refuse before
publication. Renewal preserves all original non-version bytes (including
order, case/spelling of names and BOM) and assigns disjoint fresh GUIDs.
Portable ordinary publication composes prior registry/Help payload edits,
then reissues the complete original map and touches known cache headers.

MSSQL ordinary publication reads and binds all 17 complete known service
rows (the sixteen `.si` entries and `siVersions`), including every physical
part, and verifies any already planned rewrite against its original size
and SHA-256. It reissues once, not as competing writes. Unchanged payloads
are updated in place (headers only), without retransmitting or repartitioning
their bytes; changed payloads are replaced as complete logical rows. The
transaction verifies complete resulting part counts, sizes, attributes,
headers and hashes. The same bound preimages enter the recovery manifest.
Neither implementation writes unrelated Params, including opaque
platform-owned `.ui` records.

## Live own replay

One clean source-sealed `iter` executable from
`cc84420a21f69199da99102dc532c6e082ca17ca`, SHA-256
`b33d33ac463f00e304be30da94c569df038ea5cfc41aab51932e59044360273f`,
replays frozen native stages with executable discovery variables and PATH
removed. File stage copies are about 3.6 MiB; MSSQL backups 7.11 MiB;
PostgreSQL custom-format dumps 251596 and 253337 bytes, respectively.
Every restored snapshot is exact against its frozen preimage. No large
application configuration or generated native cache is part of the test
fixture or repository.

| Backend/build | First Help | Second Help | Owner synonym |
| --- | --- | --- | --- |
| File 2214 | `fcd177490a6a4145120c290689cfc0effe380a698fc15068a0d3529225939a22` | `736273a22d2500347444b6a2666f29040a93352e00d1d73d0195b8c8de8dcd04` | `03cd69e82d620f139393f8be666a3613167c5ea448210afdce023d1e4fa17c04` |
| File 1529 | `75f42a914d2fe07ac59a25aaea030e68e085bc14fa03f1a2ad444a406b512812` | `3f2ba6558ede41e67d56e7b1708ebb63810f72e0925a3786d363978e0460e274` | `97d5f0354a5460d2b1f6ef53270a5f3706ec38ee7bce17f0614abaafedbba74e` |
| MSSQL 2214 | `64c3ffe8c728682476cbd320285a7b19402915a4917335d127ba91f69a2c382c` | `4c36740c0fefead0755edadd2c88e214648782edaffa38668dcf830bcf649b15` | `506349017557978a3e47caff6e0eab24f63d0513ef0d4413e52c81f49ff4f1f8` |
| MSSQL 1529 | `0702ead75008fa9e91344e0e0dfe737a808816c5ecf6e27ce40fffc4decea299` | `f4bad1bbce1ad04f2d1b8616d8e42108f0a959637f1e2b0e70741eab4bdffdc9` | `7f8c85665c8c856b414337e21a2e4cea7705a8e3c5bb26e1e599fdb8fa50f9dc` |
| PostgreSQL 2214 | `af7747b4da995dc437f200e6d00011799ece62680fdf5b8ec0d028b41a5f326b` | — | — |
| PostgreSQL 1529 | `9304386fbc5dd1d02ee06187c9479ea88cc8319cec58c1b3a8ef6da4f89d1763` | — | — |

All 14 candidate receipts have zero differences in the 17 known inflated
cache payloads, six master Help streams, raw CONFIG payloads and DBSchema.
The stage is empty; all 16 GUIDs are new, unique and disjoint; all 16 cache
headers are renewed, the map's Creation stays and its Modified advances.
Unrelated Params including `.ui` are physically unchanged from the stage.
Every File recovery copy and empty repeat is byte-exact; every PostgreSQL
repeat preserves the captured full service/schema snapshot; all owned SQL
databases are removed. Every MSSQL rehearsal returns the exact full SQL
preimage, and the committed operation saves 23 exact bound service parts
(six master streams and 17 Params). Their headers, sizes, SHA-256 and packed
bytes match the frozen stage; rehearsal and actual recovery pack hashes
are identical. Empty repeat preserves the entire captured MSSQL state.

Permanent strict map, composition, portable preservation and multipart
header-only SQL regressions pass. The configuration apply crate's 292
tests (13 historical ignores) and all 31 small File snapshot integration
tests passed; affected Clippy with `-D warnings` and the physical adapter
policy guard passed. Structural DDL/dynamic generation remain separately
scoped; this receipt does not claim those transitions.
