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
