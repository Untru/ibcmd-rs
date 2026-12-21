# Descriptor index policy review for #1354

The scanner reports the following `name-special-case` changes in
`crates/ibcmd-dump/src/mssql_dump/` against the integration of #1405.
The total occurrence count falls from 7,240 to 7,223. Counts outside the
affected statements remain unchanged, including stale entries.

The three added fingerprints cover storage syntax (category R4 in
[the adapter review](physical-adapter-387-review.md)).

- `4fdeca` replaces `8d9b9b` for an exact empty `Pattern`. The projection
  now reads the pattern using the declared field. A nonempty unresolved
  pattern must still be refused outside extensions.
- `92a27f` checks the same prefix as the former `field_starts_with` call.
  It is now visible to the scanner because the projection calls `starts_with`
  on the field selected by the schema.
- `f1e63e` keeps the existing attribute revision boundary explicit. The
  previous type index admitted revisions 2, 4 and 5. The general schema
  also knows revision 3. The index keeps rejecting that revision until
  its projection has evidence. `information_register_type_index_retains_its_attribute_boundary`
  compares revisions 3 and 4 with the same payload.

The removed fingerprints cover the previous `Pattern` test, literal
mappings of indexing, history, search and common attribute modes, and
superseded layout checks. No scanner rule, scope or test exemption changed.

| File | SHA-256 fingerprint | Before | After |
|---|---|---:|---:|
| `mod.rs` | `35048b6112a26ce9bc624a05e9a7410dba03209c09c592775c77f43e0dbb3e97` | 1 | 0 |
| `mod.rs` | `4fdecad23c6cd3e95131fbf3b374ed5d7bf300e420d80befdfa8a3fc0e2d5e5a` | 0 | 1 |
| `mod.rs` | `51ab541bc4272dd733abb5ee7b64c13fc72446855fc536725edc2f69fb631d5f` | 1 | 0 |
| `mod.rs` | `678c120c33fb83763f5c0af7761838a1ddc5d35d59a36c4af8218ac15977d067` | 1 | 0 |
| `mod.rs` | `6d5f3eb3e87e4f0f2d8167d06f8e9086634a96bf0779a63363f812475e6443ae` | 1 | 0 |
| `mod.rs` | `7e95701b1b98eae0aa0be3d218627d76eabea2a5ee38c7b30c28a424d1f335d6` | 1 | 0 |
| `mod.rs` | `85b6a9dcc54748fc4217b8e7e103729fcaa1531969aadba91e1f29bb37efc859` | 1 | 0 |
| `mod.rs` | `8d9b9b33e523a880898dfa06a70fe9ed3cf4477325c9eb2f7d80e96d16b83fb4` | 1 | 0 |
| `mod.rs` | `92a27f1600a980db2520dd28d9daa2f30f12939ad5b4390287feb569350e9038` | 0 | 1 |
| `mod.rs` | `c133760ec0dce8814ff502137592b0c7840576294835d53360ef414ba5834f50` | 4 | 0 |
| `mod.rs` | `c6b5101d7d23760501909cf437e5d640240e40fe0058717e22cc9503b9eb5647` | 1 | 0 |
| `mod.rs` | `df4f1379e03d82baa9e125230e97f4593ca18d2f41b238aa835264dfc859f39a` | 4 | 0 |
| `mod.rs` | `e6be435f14ac9d5414e1281c4ef3542bedc7530520d32f442a4b1cb61a8a895b` | 1 | 0 |
| `mod.rs` | `f1e63e8742f6da1cacb9f96f955364d8729ce494f51f038fb2d7cf7e5c4cd451` | 0 | 1 |
| `refs.rs` | `54bcd7d5c7ab4dfc04e7f421008fb21d2a7df2d025fbc0260f8574f72c2fdc57` | 1 | 0 |
| `refs.rs` | `5fe8349f8a60a1f4fa19251ece51a23d7ac69044fddf877cd3539ba79454569c` | 1 | 0 |
| `refs.rs` | `ca04fb246b6830c5d7a76c0116e99a9d096bdf19e429a62509a28ebb3974ac2c` | 1 | 0 |

## Register and attribute follow-up

After the first pass, the move to named owner fields and stored attribute
revisions removes 18 occurrences and adds five. The total falls from
7,223 to 7,210. The removed file `legacy_child.rs` had no fingerprints.
All five additions are format or metadata kind tests.

- `7e1410` validates the tag of the typed header in an older attribute
  before using that header to classify a name.
- `20c872` compares the declared WriteMode with `RecorderSubordinate`
  after decoding through the schema.
- `2e6bf9`, `3b72dc` and `f52eb5` retain the DataProcessor and BusinessProcess
  branches. Their conditions now accept the attribute revisions described
  by the schema.

The changes below are relative to the first table. No scanner rules changed.

| File | SHA-256 fingerprint | Before | After |
|---|---|---:|---:|
| `mod.rs` | `081d849044b25c4788ae5a1ccceacd6e2f63e852fb9f735851fa0595935e8e75` | 1 | 0 |
| `mod.rs` | `0db054bddd6d36f66e7275f0bd3407fa14e243d287ddbc0a9118ab823bf751e3` | 1 | 0 |
| `mod.rs` | `1a466217b8c8cb5d39ed0115e154f165549279966360e91eacfdbdb71ab5b681` | 1 | 0 |
| `mod.rs` | `276329ad38e4e9f7825e376243ac31c197268187f92ec33658e3c84a924eef02` | 1 | 0 |
| `mod.rs` | `3a3d0fe7bf96556c9ed25928b6f08cbf4f1be281ae68a6e0bd85d80a3f2d17c2` | 1 | 0 |
| `mod.rs` | `48144b3361933d29efd6fdd4ac85a6283e419168f24960467364f6c5847cf754` | 1 | 0 |
| `mod.rs` | `5f9b8a05f6d7a3a69822cda291b71f31b92d30ea0a040ced4e41e9870022ad08` | 1 | 0 |
| `mod.rs` | `69e75a786510196b81abe7bb00858631b2920875a40bbfa3cf101548b8df641f` | 1 | 0 |
| `mod.rs` | `7e1410ae3096235b5c69b85689130b3c7d864c1dcd3620e4927d52283e28bd9c` | 0 | 1 |
| `mod.rs` | `85566b40f045fc3643aba7bb55bf454a09b7908941d42fe4913b2dedc057ec6e` | 1 | 0 |
| `mod.rs` | `865b3c09e0e7988fde7f0cb4e8cfe85836f38237cc4b08e44b5e89be570e4741` | 1 | 0 |
| `mod.rs` | `93d606077acc68c2010920d1385ae2310cce0e91a7445a3d97c89508370dca9b` | 1 | 0 |
| `mod.rs` | `d77015c69da449f091175f4a95051e69ab1f82717d9c42f5e053067d54afe5ce` | 1 | 0 |
| `mod.rs` | `da6f512afec6b248e2df8c58ccff7f7ee6adb5378cf84aec0245f7fbb1f663d9` | 1 | 0 |
| `mod.rs` | `e72e1141bf36853b07997e626b944bce26c39d0fda2b7867c9e6a22dcb4f822e` | 1 | 0 |
| `refs.rs` | `024c1999867541911e6a2a1252c37d1c12d327b223c7f6c73131e01c1b1128e0` | 1 | 0 |
| `refs.rs` | `121dcf3a6c496b66cd5b1cdc8c419abcb2d5a48895fcdad352ef60f7e63614c7` | 1 | 0 |
| `refs.rs` | `20c872492f2f5bb3e62453d299690ad9fe19b084891f56cf1c96df25a0dc8386` | 0 | 1 |
| `refs.rs` | `2e6bf9a5b3255c8b5faaace81051de0b52d5bae4b2b2c8ee66e50d73aba04514` | 0 | 1 |
| `refs.rs` | `3b72dcfe1ed71b47591f46b5f5f04fe676114c9de825fb59276926414150ed22` | 0 | 1 |
| `refs.rs` | `3fc647523d05c93161727930a4ca2b86791f1f6e9392f5c4272a37a6994d2113` | 1 | 0 |
| `refs.rs` | `d56c082ef5cfeccdda6ff1d329d309521270dcaf956ab3365df08114e2b39f3a` | 1 | 0 |
| `refs.rs` | `f52eb5c0186d251493439d05141914024474aaf07630c33cc0a007e20a3f5a1b` | 0 | 1 |
