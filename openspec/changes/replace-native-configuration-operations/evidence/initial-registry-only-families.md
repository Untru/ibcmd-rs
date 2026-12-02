# Measured descriptor-only registry families

The public 27/85 native cohort has two auxiliary controls and two mixed
configurations. Its reference manifest SHA-256 is
`1e7885aca063e88f99a46a7dc48a8656e387c81aa3e0350b2fd241dbf5d3867b`.
The mixed configurations contain respectively 35 and 38 new owners from
ten/eleven measured families. The native service comparison changes exactly
the metadata registry; all other 15 SI payloads and DBNames remain equal to
the matched auxiliary control. No separately stored asset or owned child
is present for these owners.

The permanent generated test failed before the new writer on both profiles:
the initial class lookup had no WebSocketClient class. Independently the
same unmodified planner replayed the two auxiliary controls bit-for-bit and
refused both genuine mixed native stage snapshots. RED evidence SHA-256:
`3b3f28db255bda64ad18f4d3c495579ec7798f5705f9c4b99db329ac3b5e5d4b`
and `fe1024989249f5296a643cc6c5c7a84f5fca1dff327ca656e1250433be583226`.

The corrected initial plan uses the schema-owned WebSocketClient class
identity and complete descriptor round-trip through the same codec and
immutable closed in-memory descriptor graph. Unknown fields, competing
names, unrepresented generated types/children and new auxiliary rows do
not provision guessed service state. The measured PaletteColor profile is
bound to its compatibility rule. The new immutable context has no host
filesystem fallback; missing and outside-root members are refused.

| Evidence | Result | SHA-256 |
| --- | --- | --- |
| Recompiled read-only native stage replay | All four cases exact complete raw DBSchema, DBNames, promoted CONFIG, 64/64 SI; no invented seed records | `4193ee9c6df3e7dfe3d88633d34b55b7ce049c51394fc91fa191e14afa5d7075` |
| 73 individual measured native descriptor AST round-trips on the two platforms | 73/73 exact | `b0241349b58376acc6efc4148c402edfbf58bc9b008b7c64d415e96b08c120e1` |
| `cargo test --locked -j1 -p ibcmd-restructure-engine --test bootstrap` | 65 passed | `b1db83ae96d8347b5076f8f8088a935a3be0f59a35ae53633c58d5ac1fa4a620` |
| `cargo test --locked -j1 -p ibcmd-metadata-model -p ibcmd-restructure -p ibcmd-restructure-engine --lib` | 322 passed | `c6fea7bd5780c79a86eded597ee7cb83307bf61b9c9a6f9a8ac6c4c3d14091a4` |
| `cargo clippy --locked -j1 -p ibcmd-metadata-model -p ibcmd-restructure -p ibcmd-restructure-engine --all-targets -- -D warnings` | PASS | `2dce3775710bf0b29f9811da58f436657bacc568ce67e48ef33ffbb409e8a2d2` |
| Physical-adapter guard | PASS | One new baseline file, twelve exact new scoped occurrences; all existing baseline values preserved |

The policy delta consists solely of the measured metadata-kind admission
list (ten literal categories and one schema-owned constant), PaletteColor
compatibility, and a closed context path-shape check. No new application name
or physical numeric slot is admitted. The recompiled read-only replay used
only publicly generated synthetic configurations, not arbitrary business
data. Independent review and actual CLI acceptance on all three backends
remain required. Four EventSubscription variants with extra dependencies,
owned children, module/package assets and remaining metadata families still
need complete measured publication; task 6b4 and #817 remain open.

### Closed context layout binding

The initial verifier now supplies the actual decoded native Configuration
shape to the immutable compiler context. StyleItem's color/font storage
layout comes from that context rather than a host-path lookup or the global
path cache. Regular on-disk source compiler behavior is unchanged.

- The same virtual root with independent legacy and modern 2.21 contexts
  reproduced the legacy layout misclassification on the predecessor (RED
  `de32da62ef3e276a92ac2b22034964af864be1fed9aec00be43c5895b96c9d70`),
  then passed with different exact stored color descriptors. A modern stored
  shape with the same legacy XML compatibility text still chooses the modern
  layout. A modern stored shape on 2.20 is rejected.
- Independent fresh native 8.5.1.1529 legacy/modern databases, each with
  public Color/Font StyleItems (manifest `9f8b9043ce4b940d70a1f49e77922ee839c1bb67e4353174c8b331e57f12da74`):
  both complete initial plan replays exact for all 16 SI payloads, promoted
  CONFIG, DBSchema and DBNames (`e5047081f5ebb6c7a4d854c4e593270431baaee65e5ea11dffe818bbc6d275d0`).
- Recompiled original 27/85 four-case native replay produced the identical
  previously sealed manifest SHA `4193ee9c6df3e7dfe3d88633d34b55b7ce049c51394fc91fa191e14afa5d7075`.
- 323 affected library tests and 65 bootstrap tests passed on revalidated
  source fingerprints (`5d33e4caae8720cf60165dc3e7c3e2acc08a5e81362113b1d3e98d1f9a3c62ba`,
  `7de26f6a300059db398808815c53c8903d2c383403d327df221b779a5743ca43`);
  all-target Clippy `40209cbcf0df5fce2c6fe9abc9c240585c5fd1c2306bfa1e3606ad44a0bdbed0`,
  policy PASS with zero additional baseline changes.
