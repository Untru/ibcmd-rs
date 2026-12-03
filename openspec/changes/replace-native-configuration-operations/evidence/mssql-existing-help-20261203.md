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

This is the ordinary existing exclusive lane; dynamic folding, structural
changes and retained-owner asset addition/removal are separate acceptance
cases. No claim about those routes or live recovery acceptance is made by
this preliminary note.
