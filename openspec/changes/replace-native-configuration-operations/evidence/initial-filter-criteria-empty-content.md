# Initial empty-content filter criteria

The closed first-apply descriptor verifier now admits the independently
measured empty-content FilterCriterion envelope. Both generated identities
and their categories are verified; all four UUIDs must be distinct and
disjoint from reserved, metadata and other generated identities. It binds
the standard-command registry flag, virtual NamesTables entry, native
Manager/List TypeIndex slots, root-order filter pattern cache and localized
presentations. Standalone filters reserve exactly one Consts name even
without a physical application table and publish DBNames/version together.

## Native measurements and scope

The 27 reference case was repeated from identical source because its first
native snapshot had an inconsistent versions count. Valid repeat manifest
`0ed53ad0f49501a6d96d2b8648a505c03b4e7759510357bd960e1bf005127348`.
The original malformed snapshot remains independently refused (replay
`0fb5a2a7f2c3e25f3fefd1b794c1570a073da0d530ce9d9fab5e8547108bde07`), not
rewritten or silently excluded from inventory. The corresponding 85 case
is from the original isolation manifest
`87ca22eec852a5d1fafb305372351d2697845501f3861b76f9667420a0613ef8`.

- Standalone and nonempty-content controls both profiles: native manifests
  `7e89baa7cbcb4e19da5ee50eab18965e6113d3a222276ff1ffd15faf95d2542e` and
  `de0bece6f2d8bd7e1afd165737f3df95b9b42a9c98cf4a4cebfbf1b98d08643f`.
- Four owner collision/localized property controls: manifest
  `fc789df6e1a07b414dbac2f2bbc7518abc43315070d1008f7cc3eb6b89083994`.
  Cache header/patterns and virtual names follow **root order**;
  TypeIndex and presentations follow native UUID hash iteration.
- Composition with enum, DefinedType, SettingsStorage and WSReference:
  manifest `523c30bec6830849aaffd58aa774821678be8c256b000db8483297f15b353d86`.
  TypeIndex inserts filter section after physical/enum roots, before
  descriptor-only generated sections. NamesTables appends filters after
  physical/enum names.
- Cross-family localized controls (filter, catalog, document, enum): manifest
  `2f5c06ad61e85e66b86c3a2742a2915bdacc31230d3f114761e407d161719b0d`.
  The presentation map is filled with filters **before** catalog, document
  and enum. On 27 the colliding catalog key appears before both filter
  keys in the serialized map; on 85 distinct buckets retain insertion order.
  This is not the same traversal as TypeIndex.
- Explicit opaque filter TypeId is valid on both profiles. Native manifests
  `4dce5755efb4195b96cdabfda8dbbfaf248b47f4f3798e860ae1247c8f497c6c`
  and `b8d9f86e0e7ae1127bacdf2e1c249800c260776d5ce99fdaddf9c94c23f46808`
  prove that the UUID is preserved as a typed pattern member without an
  additional current owner. The same strict UUID syntax check distinguishes
  this valid wire value from malformed identity text.

## Complete replay

Each control matches all sixteen inflated SI payloads, raw schema, complete
DBNames, actual emitted names/version contract and promoted CONFIG.

| Input | Cases | Replay SHA-256 |
| --- | ---: | --- |
| Reference 27 | 1 | `19a39fdf8f9c751d0ebbd0611305309f3faeeb4a0878dfa33c2fe7201b1066bd` |
| Reference 85 | 1 | `c7141b4028c9c28b8d528411e3f624fd68e7abae05ad5d4a98b07d6576d21221` |
| Standalone 27 | 1 | `609edc48a92ca64e85a675c3335af5b2305f87bd726c96ff1e8e4d7584b30888` |
| Standalone 85 | 1 | `f4dd21a166bb3481aa9494c4dbfa967878969b758a23d7d8f293113e7d59420d` |
| Collision/localized | 2 | `edd71ff0b8b66ce1bd0d1ed5db849a7734d2db5c225203ad0ad6cd124ef603d0` |
| Composition | 2 | `e29164a16d1d665213a2e3938d492290166af7e1999521bba5a8d1238bdcf186` |
| Cross-family presentation | 2 | `0e37ca4dfd9b33d8c27a31a0375f05b4de65b62010099be377e6de03c16e7d94` |
| Opaque TypeId 27 | 1 | `cad1b2897615be14dcb7336e822a5829c1acc5627d1e3660c2e74dbf4c9bde92` |
| Opaque TypeId 85 | 1 | `fc432d30752f00c6eac738d30f6db8d24fd8589b506d222990b06383d057f03d` |

The composition controls include two enum relations and three actual
generated records in every case. The original generic replay helper's
empty-record assertion was inappropriate for that input and is retained as
a non-passing historical receipt. The composed helper verifies all typed
definition bindings and compares all three generated rows to actual native
rows as well as every cache and publication fact. No generated records
are dropped. Helper SHA-256
`269453039592452df815f3de2fd37805d08ab6fe780355941b68b452ad75da9b`.
The general helper SHA-256
`cdeefd24cbe763993bede0b878efa7cf24a3f9eb806cdd67825ad62f19e3e82e`
also reproduces all sixteen prior reports byte-for-byte (28 valid controls,
448 SI rows and the distinct historical malformed count). Thus 40 valid
controls, 640 SI rows and the combined generated records are exact.

Permanent unsupported-filter RED SHA-256
`f7210a59d72a89c748adf99adc81275583f26d54eee022d2b7c654929dd3e6c5`.
The first mixed local test deliberately uses a synthetic document reference
UUID, unlike the native reference fixture; the local expected hash follows
that test's actual identity. The separate complete native comparisons above
use each actual native identity without normalization. The initial composed
replay exposed the presentation order mismatch; permanent RED SHA-256
`8412ec7c46d29ea9ac29d2e2aca8d8404c79018b6af1228f8ac76cde967ff764`.
The final suite exercises standalone/mixed allocation and flag/cache
consequences, cross-family collision order, aliased and reserved identities,
malformed pattern UUID, extra descriptor fields, undeclared assets and an
unimplemented physical-content case. Bootstrap 76 PASS
(`b35f4053534bc26934f7db75e42ee85d5f359af941c8cdd4138e367e57e9f32c`),
372 affected library tests PASS, one pre-existing opt-in ignored
(`7e2d62ee2297acf5fd675329b9236ed14394f13994a96436ca0e7c5ee6f3930e`),
all-target Clippy PASS
(`1f1a0aa9feccb3475f3bc03b57ca9dc33e65d05424c864e7dd552f6b4a016528`).
The final positive opaque pattern regression was added after those runs;
the same full 76 bootstrap tests and engine all-target Clippy were repeated
successfully (`3298c298ae5c178b0db27bf0e2f8026dfa4c59a24258519e6fdb3559a4667ebe`,
`cb99ecac653e74801471cac391ebacecb2fde0b5d271904144c6f85ef9bd4c67`).
Format and pinned strict OpenSpec passed.
The new policy record has zero occurrences; all previous 401 records and
their fingerprint/count values remain exactly unchanged.

Nonempty Content changes real physical indexes and names. The valid native
nonempty controls currently refuse before returning a plan (replay
`d54e5a331bc2943618b3c188d633be4fb9b7a70205fc4c9544d854339b7a8267` and
`8f161732e286c75a86663d88cdd215fbc9c764543e1c5ffd6c0602d6bb31be2b`);
this is unfinished support, not a native restriction or acceptance result.
The additional native combined/preindexed main and tabular member controls
completed on both profiles, manifest
`cbc18c8241a52ff0ffc1e34252d717c849747155986a3e10eedd6fc008372b48`.
The next implementation needs to account for the measured member maps,
index deduplication, native ByField name allocation and actual executor
publication. Filter owned forms/commands, other families and full #817
acceptance remain open.

## Independent review corrections

Review of the earlier frozen `471b20b8` identified two bounded correctness
issues (report SHA-256
`528b58cfacdf0ed9d41ad8346c6df7474264a49f076d52cb79b52bb1aadb3184`).

1. The first-apply presentation insertion order must not widen the older
   incremental cache rewrite path. An actual incremental `add_object` with
   an existing filter key reproduced the admission regression (RED
   `fb88b749ff5259f332c55bba578f9765b005ee5be5c949d0af8439b6aa3e3acd`).
   First-apply now has a separate measured initial class order with the
   completely represented filter/catalog/document/enum inventory; the
   existing `CLASS_ORDER` and incremental refusal are unchanged. The
   permanent rejection test also checks that the old cache is unmodified.
2. Exported localized XML uses normalized line breaks; the cache must
   restore the stored string representation, just like descriptor compilation.
   Native multiline controls on both profiles preserve `Line one\r\nLine two`
   and explicit CR `Line alpha\r\r\nLine beta`. Manifest
   `dfbcfcadb5a4b9e55e44f1eba90a0a185f073058cc8aa8a13bd6bec998a9dfe6`.
   Permanent RED (`11462769c8a915eeab8bbe4ea07cd024fd06978ee9bf1dcd90970184961b0275`)
   shows LF storage under the old logic. The cache uses the shared
   `native_text` conversion, preserving both native cases.

Final 78 bootstrap tests PASS (`b9e27498083e29be7700a8c219504e3a02ce4c186973b55dc28fe05030d1852b`),
181 engine library tests PASS with one existing opt-in ignore
(`09cfc0bb0c0c79f49b2288a66ca0cebaA2f90ee3382cedc596af61e59102f00c`),
engine all-target Clippy PASS (`7fbc1abf7714a01098a3a859b87311531540fe8b06c40cc034db871233e1030c`).
All 28 previous comparison report sets are reproduced byte-for-byte by the
newly linked helpers (general `68eb1b8ec5e8785b83b89a45a15520484e772585797ba39760a63cf0b1336d19`,
composed `3056194b21ff0d02d0874e337bf541053a90b671210a0b7d9a6ef9737b7944f4`).
The two multiline stages also match all sixteen SI rows and publication
facts (replay `1c71193fd8f1ce31f8f30902f4d6e7fde88d67e7c91ac5cbc9c900d3663ee15b`).
Cumulatively **42 valid controls / 672 SI**, all prior refusal receipts kept.
