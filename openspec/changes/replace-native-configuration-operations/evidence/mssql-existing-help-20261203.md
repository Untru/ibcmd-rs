# MSSQL existing Help service publication (exclusive, ordinary stages)

## Failure and native reference

Two generated Catalogs, one Document and two Language objects exercise the
same multilingual Help control as the portable File proof. Native MSSQL
selected import/apply on 8.3.27.2214 and 8.5.1.1529 measured these sequential
stages: change first Help page, change second Help page, change one owner
synonym, then repeat with empty ConfigSave. All stages have actual native
SQL snapshots and verified copy-only stage backups; no native process is
needed to replay them. Native reference manifests:

- 27 `f3e5e54ba860c675ba82c74af50cae2a3d33a0f352b8f452ea6fc806f9dfa8e3`.
- 85 `f3fb1afffaae8db211abb9ac8824459b25644861652b56d35cd9ca9ade11c5a7`.

Replaying the exact first 27 native SQL stage with unchanged preimage on
clean commit `e49331ecc` publishes the complete CONFIG and DBSchema, but
misses all six master HelpSearch streams and HelpProps. The registry's
separate localization-order difference is reproduced independently. The
native-free failing receipt is
`bca8720164421093f05c02eb6a2bd751d470b8103994904cd780c02cc2d78b59`.

In the native MSSQL stages, the master streams keep their original Creation
and renew Modified when edited. HelpProps renews Creation, Modified and its
siVersions generation on every admitted ordinary stage, even when its
inflated content is identical. The separate native 8.5 no-Help Catalog
comment stage also shows that refresh.

## Implementation boundary

The existing exclusive planner now evaluates the same schema-owned Help
owner/asset identity and default-language/master-index algorithms used by
the portable planner. Only complete selected descriptors, typed Help
bodies, version maps and master streams are transferred, not unrelated
module/form body payloads. Checked input name sets include absence as well
as presence. Under the existing transaction/table locks, exact physical
headers, complete part counts and bytes are compared before any publication.

The write replaces every part of each logical Help service, with a shared
total DataSize and transport chunks, preserving native master Creation.
HelpProps/siVersions changes compose with prior registry changes instead
of introducing a second version-map writer. The old parts and their exact
headers, sizes, hashes and payloads come from the bound publication plan
and are written to the recovery pack; no later unlocked service reread can
substitute a different preimage. Unknown framing, inconsistent parts and
drift refuse publication. The transaction validates the complete new
physical part roster and digests before commit.

The separate exact-build 8.5.1.1529 capability admits only the measured
retained Catalog/Document Help pair. The complete staged inventory has an
active physical preimage, both the descriptor and its schema-routed Help
body are present in each pair, and the version roster is unchanged. Every
version delta is covered by the staged inventory. Both complete Help
bodies must pass the native codec, and any changed descriptor must have a
conclusive nonstructural verdict and pass the shared raw display-header
comparison. No new/removed object, unrelated body, structural publication,
extension, change registration or dynamic history is admitted by this
capability. The previous limited Catalog capability is not widened.

## Native-free replay and recovery

One clean sealed build `7dbb5ad8421ccfeebee48606d9d486fd9492a4a2`,
binary SHA-256 `c69a88cab4d28eb39bd47ad7305ce17fd3ae7aa0c1e64a5fa7f409d3a73e00fc`,
replayed all six frozen SQL stage backups (each 7.11 MiB) on disposable
databases with the platform executable discovery environment and PATH
removed. The stored reference manifest hashes above were checked, and the
full restored physical preimages matched the native stage. First the own
SQL `--rehearse` transaction rolled back to the exact full stage; then
the drop-in exclusive apply ran and was repeated with empty ConfigSave.

| Exact profile | Phase | Receipt SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | First Help | `5856c033c8f12a3635074b315f4b33ac348bb359b14c7bbd866b5b327407ba4e` |
| 8.3.27.2214 | Second Help | `4ae8257c5fede83c4a9b64c47d8ec2c61d16f24f60a2f0bda58bb2635897365c` |
| 8.3.27.2214 | Owner synonym | `acca9d4a159f9bb0fc5046d5e29c8523f3c7a0311ed135e5f9d997a18b742f8b` |
| 8.5.1.1529 | First Help | `332ebfe741c9ce4205a212a8de9708cbee2a3cb8db6e51a307da75bae7c1daad` |
| 8.5.1.1529 | Second Help | `c4fb456bf5586650fd80a39efa24dd56e2b8d4b00c5de6ef0dcffd1f9d66e70d` |
| 8.5.1.1529 | Owner synonym | `ee2ce107bea36ad363076ac57f6030fc013ea2081d8c56a4ba3f7999a9525522` |

Each replay has zero differences in all 17 inflated known cache payloads
(DBNames and the sixteen `.si` rows), all six inflated master HelpSearch
streams, all raw CONFIG row payloads and DBSchema. ConfigSave is empty.
The entire SQL snapshot after the repeated empty-stage apply is unchanged.
Each recovery artifact contains eight bound physical parts (six master
Files, HelpProps, siVersions), all of their headers, complete payload and
SHA-256 equal to the exact frozen preimage. The rehearsal and committed
publication's recovery pack SHA-256 match for each case. Every owned SQL
database was dropped after its receipts were recorded.

This is cache **payload** parity, not byte equality of generated service
GUIDs or timestamps. A separate measured native service epoch refresh
renews all sixteen `.si` GUIDs and headers, while this implementation
renews only its changed rows. That transition is a separate follow-up;
opaque `.ui` platform-owned records are explicitly preserved. Dynamic
folding, structural changes and retained-owner asset addition/removal are
separate acceptance cases. No claim about those routes is made here.

The limited admission unit and the bundled-profile policy test pass;
both affected crates pass clippy with `-D warnings`. The physical policy
guard passes after the predicate-only refactoring `b7c66a458` (which
does not change the sealed build's runtime predicate or admission).
