# Nested external-source descriptor graph (#817)

Measurement date: 2026-12-03. Exact native builds `8.3.27.2214` and
`8.5.1.1529`. These are tiny generated standalone configurations (about
3.4 MiB File infobases), not real connected external datasets. No external
data connection was configured or opened.

The source compiler now supports the measured root, Table, Cube,
DimensionTable, inline Function, Field, Dimension and Resource descriptor
layouts. It binds the exact source index, validates the typed form slots and
all generated and inline identities, and checks each child's complete
namespace-aware source projection. The independent reviewer reproduced
wrong-form-kind, duplicate named form, stale generated type and field/type-ID
collision admissions on the first Table writer; all five refusals now pass
without changing valid field references or expression content. The
operation-local name/predefined index no longer reopens captured type names
or reuses a predefined UUID cached under the same path by another operation.

## Exact descriptor comparisons

Native source trees and complete compressed row snapshots from 22 compact
cases (11 per profile) were frozen before the candidate replay. A standalone
probe linked the actual compiler library at `b07e72804`, loaded each native
export and compared the entire inflated stored descriptor. The oracle
included standalone object/record data, typed fields, both key-list shapes,
cube resource-only, cube/dimension, mixed roots, and mixed Catalog/Document
configurations. The sealed replay index has SHA-256
`48b2f18cffd4a12cf8d059d0806ca27f2852de5c91e1613bd0315a927b9212a5`;
probe executable SHA-256
`e606aab071f23c2d146aefaa543346a5040843f9f90db74c12c1b6a2ffc340c6`.

| Descriptor | Verified | Native equality |
|---|---:|---|
| ExternalDataSource | 24/24 | complete raw bytes |
| Table | 22/22 | complete raw bytes |
| Cube | 14/14 | complete raw bytes |
| DimensionTable | 12/12 | complete row with exactly the bound native hidden IDs |

The DimensionTable hidden `MEMBER_UNIQUE_NAME` and `PARENT_UNIQUE_NAME`
identities are not in Designer XML. On both native builds, **every full
XML reimport** (unchanged source and then a changed Comment) regenerates
both v4 IDs; apply publishes the exact staged pair. Native receipt SHA-256
`6c991b39273673da609a531788c3ddb3a9b2c816a1aeb93fc66cf0d0a18ec637`.
Fresh source compilation creates its own corresponding new identities. The
stored-descriptor verifier reconstructs using the actual two hidden IDs
from that stored record, then requires equality of the entire raw tree;
it refuses a duplicated, non-v4, source-colliding or incoherently referenced
identity, or any other changed hidden field. Independent probes passed both
dialects, with eight distinct IDs per dialect across four fresh compiles.

## Native TableDataType source normalization

Native accepts ObjectData with zero or multiple keys, but normalizes the
descriptor to NonobjectData; a single key retains ObjectData. The measured
two-key matrix receipt is
`22e61243a7741347d36ac2592292b775020ef7088919745c01380ab3d44cabff`,
the two zero-key native commands receipt is
`c66bba121f129e6e51977d2f5561c58c83c3f321d80aa472bf4580264520359a`.
The old source encoder's multi-key regression was RED (`Atom("0")` instead
of native `Atom("1")`). At `6c51500ef`, the namespace-bound source
projection permits only this one explicitly measured property normalization.
All four original source-to-native-row comparisons (not merely comparisons
of canonicalized exported XML) were byte exact: 2172-byte multi-key and
1668-byte zero-key rows on both builds. Replay index SHA-256
`88c839686ae666186a057bb3473a9887481172d319c22e247803b6e28d1246ac`;
probe executable SHA-256
`95ae25047aa0012796cb312a9c4b01a8fe62a07e3bdb7b3e15a8330c3b9f0fc6`.

Verification: metadata-model 107/107 tests; metadata-blob 234/234 on the
operation-local name-index increment; affected all-target Clippy `-D
warnings` and physical-adapter policy guard pass. The baseline adds only
the new `predefined_names.rs` file with zero occurrences. The new hidden
ID generation uses the existing UUID dependency's v4 capability.

This is descriptor-source evidence, not a claim of all actual backend apply
scenarios, owned command/form body variants, arbitrary existing changes or
the complete #817 acceptance. Those gates stay open.
