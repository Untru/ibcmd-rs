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

## External data sources and descriptor projections

The EDS migration removes 16 occurrences across 15 fingerprints from
`ibcmd-metadata-model`. The descriptor projections remove another 30 and
add 14. The combined limit falls from 7,210 to 7,178. The scanner and
its scope stay unchanged. The table records each affected fingerprint
relative to the previous section. Here `lib.rs` belongs to
`ibcmd-metadata-blob`, and `root.rs` is the CFE dump adapter.

The 14 additions reflect changes in the surrounding expressions. The
owner dispatch still selects the schema by metadata class. Code type,
folder hierarchy and recorder subordination are comparisons against the
XML values of schema enums. The journal checks its existing envelope tag
`1` with the collection count taken from the schema. The declaration
index accepts only the canonical owner revision. No check uses an
individual configuration name or UUID.

| File | SHA-256 fingerprint | Before | After |
|---|---|---:|---:|
| `attribute_export.rs` | `170b03bcb4192c52f3ef2f02b52d304e3b7dbef1f20fc0f95b6f5dd24e74c8fa` | 1 | 0 |
| `external_data_source.rs` | `08d1a14504176dfee279a1c431cd73131e71d5a94ff8474e1f8ec01844e8e6e1` | 1 | 0 |
| `external_data_source.rs` | `2e5015586057997a0278a5916ba7166f39f1c0a726eb8ccd24cd0a9bc17170f7` | 1 | 0 |
| `external_data_source.rs` | `398134c6956655d176bcf85222eca96aabb3e334fcb9686aec76be55711771ec` | 1 | 0 |
| `external_data_source.rs` | `717f7dd5ab154b52a3d7246ff4bff9b533ff5132da8a648f0d1464745a27e1a9` | 1 | 0 |
| `external_data_source.rs` | `812c9b38fde7bb01294e50f184d3f2e33c376f3833ffb5c446e11d6ffe1eacc7` | 1 | 0 |
| `external_data_source.rs` | `8fdd511a2aaa8ce07a3bf19da990a58568b559fdb6ee0135874017097b02b603` | 1 | 0 |
| `external_data_source.rs` | `93f03ae51b66bb2fce94df66aace638fabed124671530d01fd9a3db78ca9a341` | 1 | 0 |
| `external_data_source.rs` | `f28fd062bf32246e8a6935a67555fe278e74fc410308326203c7e7d89d581117` | 1 | 0 |
| `external_data_source_children.rs` | `153c25195c9f8c81ee554f6f32d4bd05b7d3985b0b47ae67af40235af540a369` | 1 | 0 |
| `external_data_source_children.rs` | `1e8b08c4cd9c91705e7d8d9d86eb965396f5e941d7fca028345277738e8c5f31` | 1 | 0 |
| `external_data_source_children.rs` | `2ac31d6bbe6265fbdc867ad43dfb3b289d96eccb8c3729eb9f615dde9ed498a7` | 1 | 0 |
| `external_data_source_children.rs` | `37ff8c3d31ad85a53fc3764424942d9d09d66965fc04a02c7d8c307b7dfc81cf` | 1 | 0 |
| `external_data_source_children.rs` | `84ca080899fcbff148662c36bf5e85b03f7a0efcc1ba0b417c98d25c642a3e61` | 2 | 0 |
| `external_data_source_children.rs` | `ff8aabb9b4abfb127ae3f1a82b5e3dd76b89dae875ebf4e73da45e8f7d72c3da` | 1 | 0 |
| `root.rs` | `cad39012d095662c8922f33c55fd248d9c0df34d3cdae07fdb27261276300a7d` | 1 | 0 |
| `mod.rs` | `054784407d166066fded4e1e7ee33ac346d9e72ea251e3f12fb64bf017b53465` | 1 | 0 |
| `mod.rs` | `1e1199747661ecf6ed537d84b46adb9c61fddd8bec8b8a2fe7b1019a4002a9bd` | 1 | 0 |
| `mod.rs` | `44bf0ceb83259299b6c703f0658cd1eeb7a17ffb0e46fcd276591fe8d1379a57` | 1 | 0 |
| `mod.rs` | `493c3503732f08da1233cb55778b4c59e87fa3e7dc549c4287da5cadc422b1ae` | 0 | 1 |
| `mod.rs` | `5df63770340f643fd3b02c336d5353d653ee60e5b401ae990bc029d2d1288519` | 3 | 2 |
| `mod.rs` | `96c883086bcd4179c2a5b394d673bd35eb38abb63c3ab486362d84e38850dc50` | 1 | 0 |
| `mod.rs` | `c7253592a0d250d411623f973c90a2f99352b1b29d7418e22cc85f230c178769` | 0 | 1 |
| `mod.rs` | `c80f29a8310bbd33e8084104dd905b62bfeb839ccf379d4379f5cfeb0a86f480` | 0 | 1 |
| `mod.rs` | `d8e65410244e0f995f92d2c674b1282836bb399e7343851376582045c1185e84` | 1 | 0 |
| `mod.rs` | `f63978c7a38ee84ad1623bd06f652ac572c946d7faf887612c728d2d141ef9d3` | 0 | 1 |
| `refs.rs` | `0a06c61ca2166e82ebfd2789f8e4c083949dde636a2b4db352db6035fe8033d1` | 1 | 0 |
| `refs.rs` | `0c33ed932c64b05883bc4e2e8f2876dfbcee4f5124336ffbd20b92aa5a83f41a` | 0 | 1 |
| `refs.rs` | `1544ca494af9d86776df5246c972f135c6ee74095ab7051aa64e57ef37237553` | 0 | 1 |
| `refs.rs` | `1f9ccfe71becac98854207151c861347847baf94b51d7da2fd7a92910ad10ea9` | 0 | 1 |
| `refs.rs` | `20c872492f2f5bb3e62453d299690ad9fe19b084891f56cf1c96df25a0dc8386` | 1 | 0 |
| `refs.rs` | `2735f6c0585f0c86628e4b58399a5cadc4d0e345820577e7f4c6b699c68ee1f4` | 1 | 0 |
| `refs.rs` | `3b37f85f25c81b643d0d5533d897fd76589ed57355ede2d1eec896cb89ff4c1a` | 1 | 0 |
| `refs.rs` | `3c2befc3d8a6145a118f4c00e33e740b194e509a162010622e344c079d8b0b75` | 1 | 0 |
| `refs.rs` | `4e798e88fb139cd481e89b995ff8aeba58935184cdf31af29f6a451d7059ef43` | 1 | 0 |
| `refs.rs` | `5028d31ed5f80baa8a386b270958a0abc96d8a54e3e6355ac2198c0cf1678526` | 0 | 1 |
| `refs.rs` | `5bf2d92d7ae0698397a8f9b7c090afa9c9a5c9af879fd1fa3b467178a0ef2bea` | 0 | 1 |
| `refs.rs` | `6d29ae5954a3a5acfa0daa7b6f67b920ee949ca16ff1cfff27802b6cc77b6d03` | 1 | 0 |
| `refs.rs` | `6f1d00c89abcc27d264a1bb94b5b743b6130f6faccd521b273f30020d6d6cfd9` | 0 | 1 |
| `refs.rs` | `7aeca1ea5e0ef888a79545feb26ef856fe7f70cb403cf20918dbb00afceb650f` | 1 | 0 |
| `refs.rs` | `869f3601046cee789463eed2c056cf2bedc2054666d7fb9451d04a7f526a42f0` | 1 | 0 |
| `refs.rs` | `9e5a40393e4fcbd9022685df468ad322b8cacc46c033fb092d1458b01818ea03` | 0 | 1 |
| `refs.rs` | `9fef17b5bf7aa053cda476f41daae19c830b3ec8e609b0796969a5de6f018456` | 0 | 1 |
| `refs.rs` | `a5c1ede9c458a0133126eece5099da087adcee23ad4c1f95719a4e9cbd01cc5f` | 1 | 0 |
| `refs.rs` | `a5eaff48f5a216adadf097e3e2de5d33b6d46378b35d2bb68a73da8404d0ab5d` | 1 | 0 |
| `refs.rs` | `c78af9846471b37cd23670f04c42520f775ce44e8da470d6558dc0389f230139` | 1 | 0 |
| `refs.rs` | `ccd51779a5c37c342438ca887fd6a4433ba3dc93f1b700f598edb4ae87788f96` | 1 | 0 |
| `refs.rs` | `d56d5f0d0c269368c4910b5f4c5d812feb94710a70c3ce96aa50c846a9bb29e3` | 1 | 0 |
| `refs.rs` | `e08e96ec0d0a385ec7efaeeb8b359b0b7edc4e545a78dcddcfa160448389dcc3` | 1 | 0 |
| `refs.rs` | `e1a0d5b49541cf23ff904f241acaf299861a13e7ae3be66bea22a39777880a71` | 1 | 0 |
| `refs.rs` | `e20ac58ead7a1a429b8f193f0ad6cc04b99b439c12946a5018d4a632a67dc140` | 1 | 0 |
| `refs.rs` | `e4eaddfb29b431afaf3457551090ba9fcc2ea75c51354c02ec9334a1976fd0bb` | 0 | 1 |
| `refs.rs` | `f206886dd21f7c16800cfad03b6fd7032a9ef9cd3e486d02464671c10d08f007` | 1 | 0 |
| `refs.rs` | `f575d424e3d5fce5a0dd72f2dd45a08fde8916b9939f605c1fb9fa41dc3ae492` | 1 | 0 |
| `refs.rs` | `fdc7f26fb0b88e06d0028b6333e8fdf02001df123b78d505b51245ea125f40e3` | 0 | 1 |
| `lib.rs` | `116bbcfcd7839d354a6c2ab972d39c8a084ebfbf0b5e5c4ca7770abbc2fec723` | 1 | 0 |
| `lib.rs` | `42bb9153b552fd88e372fa153f09672faea79d257e01a48efe0bab200c09bd6d` | 1 | 0 |
| `lib.rs` | `944e345a91da9b06e750d16b781dbcb64c152ed1cbd804c0d9068c9b17be057e` | 1 | 0 |
| `lib.rs` | `c90d01d5a0286bd8bbf407fb3bb59606af47ff33b145855e180fb43af65b367b` | 1 | 0 |

## Configuration families, registers and EDS emission

The reviewed limit falls from 7,178 to 7,161 occurrences against #1409.
Seven UUID literals in `refs.rs` were copies of the configuration section
IDs. The root layout now reads those IDs from the format schema. The register
and enum readers also lose local matches. The four replacement fingerprints
in `eds_export.rs` describe the unchanged directory mapping in `dir_from_full`.
The four keys are ExternalDataSource, Cube, Table and DimensionTable. The
mapping still rejects unknown kinds. No project-specific names were added.

| File | SHA-256 fingerprint | Before | After |
|---|---|---:|---:|
| `patterns.rs` | `0a2a3879dedcdb4da0817a1774a14f2d26884463bb20589503435facd5eedfeb` | 1 | 0 |
| `patterns.rs` | `157aedd1b50258a940a6489d05d9021ffc18859df3a9d46a6b9a1f83eb2f7b78` | 1 | 0 |
| `eds_export.rs` | `3ca21c29112d57d1508c273f606345842010a3faab4859c2f27f5f4a066790ea` | 1 | 0 |
| `eds_export.rs` | `8997b346e9b5ccf96463d39a3682e3a62b51d4a4520a7dd8be607803a4bed3b8` | 0 | 1 |
| `eds_export.rs` | `8c01cd7185f8c63ae33248a261277524be478908710a0aaefc81d6cc595d675e` | 0 | 1 |
| `eds_export.rs` | `93ea956337c0a0a64a20a387e6c5145f0b076438dee9659cfa92797d8e9953af` | 1 | 0 |
| `eds_export.rs` | `94abdf825b1eac978ef1b358f337c6353fd8e797f38e42f6cf1cb0df0fa9479e` | 0 | 1 |
| `eds_export.rs` | `9692aad1b201cfb27356f6b1e2482067736d2e3c3f1567e806019f765296e709` | 1 | 0 |
| `eds_export.rs` | `a6201b688abef2f9e216831478134d22bdc596f97e2fda308a5194f286452ff7` | 0 | 1 |
| `eds_export.rs` | `cb422257e1ca4f80602198bd4c22dfe404e8052a68ea523e961734deef8eafc8` | 1 | 0 |
| `eds_export.rs` | `db118db2574db91a47404d45cb546f1603cbaa3e18cca9bdf21d2e9ec611df8a` | 1 | 0 |
| `mod.rs` | `576ac94909ae8f323841019f28a70883ea980d09e3f63b6478d078a5db53b30a` | 3 | 2 |
| `mod.rs` | `7e1410ae3096235b5c69b85689130b3c7d864c1dcd3620e4927d52283e28bd9c` | 1 | 0 |
| `mod.rs` | `9984058f52355707f4124455128494cc61a234bbcc3574fe45ee127b5db91fb7` | 1 | 0 |
| `mod.rs` | `bcebe1f0e7f8b0b3ee2e728bc6bc25e3c29990228b7f5a18bfae6718a3072e47` | 1 | 0 |
| `mod.rs` | `c9b26599262073a0035964532efb01e4bc5be8d83f4fed7ee4aa1905e540397d` | 1 | 0 |
| `refs.rs` | `0c793bdceb6bf484118f3c5f5d1f65fa9a96dd146e003b4fc12e2821e6eb27c1` | 1 | 0 |
| `refs.rs` | `5aa6c0679b16a3c6c8318449a0c423bd2ad0af7aa0f691a4898d8d1830e4acba` | 1 | 0 |
| `refs.rs` | `62ee104d17a02fddae422e096c437f29d86ca9afcfc0cec1592f1cba0c19a00b` | 2 | 0 |
| `refs.rs` | `67714ecf825998dd4092930eb2799fcba41301817acb0f7c558a1e6639859812` | 1 | 0 |
| `refs.rs` | `7f72e8ffad03cf2386e8ca23272828bcccaedfffc6d916ed018fa8eee7caba8d` | 1 | 0 |
| `refs.rs` | `856c1063bebc83443320763dcd7a3a18dfbc9348685b783682e8853b95b3ced8` | 1 | 0 |
| `refs.rs` | `9ec992007c635a2d1cd8410fba1d99666949538fecf351c9611dd41b0d9306ab` | 1 | 0 |
| `refs.rs` | `d8ea13777180b17cfe246269969eafc43f4130a570f7f5ec9dad74a0bd3a0130` | 1 | 0 |

## IR property projection and shared type decoding

Against #1412 the reviewed inventory decreases from 7,161 to 7,129.
All 29 fingerprint changes are reductions. The configuration writer projects
both compatibility properties from their IR fields and still validates the
target edition and layout. The shared DesignTimeRef resolver preserves UUID
spelling on named lookups and uses canonical case for wire values.

The register bootstrap comparison already requires a dormant, empty string
before querying its declared type. It now checks the type directly. It still
propagates a malformed pattern and leaves an unresolved type unresolved.
The old local XML value decoder had no remaining production consumers.
No allowances were added to the policy.

| File | SHA-256 fingerprint | Before | After |
|---|---|---:|---:|
| `root_export.rs` | `8c31401d7e19fcea85692e05d6532d6fc4500e017e9abdbdc806487792ce8316` | 1 | 0 |
| `types.rs` | `4c572bd39fad43a835d0f5a5cd541971492a2951fb9ba5ddb1e5a0db4f7be8d3` | 1 | 0 |
| `types_export.rs` | `04b8aaea9862aab1e3d8ef40f4130ac02f8e891da889a3a9bfb1ca69d6db0da9` | 1 | 0 |
| `types_export.rs` | `069e6aa4fc318f41a5c472938e1e12ccf23ded5dc30a1d784b8b07a8cd9eb832` | 1 | 0 |
| `types_export.rs` | `1d5f70be139e76062c0f479e10eb7ee20a3e92995ae58516ddda29226d494a1c` | 1 | 0 |
| `types_export.rs` | `3330a22a88809bc87d6dae31f2e27559c49df066f6eff12cb01fcf12ca8d9a1d` | 1 | 0 |
| `types_export.rs` | `4943aa36784f6192c9d0ee1228641392f3f08f734b2441b5317bd1bb8bd92330` | 1 | 0 |
| `types_export.rs` | `5d740e1851088809d7d6d9769ae739198289ab0549c8bb169e78e9254a9b459a` | 1 | 0 |
| `types_export.rs` | `65ae5b1ab719d9ae5e79eb82a201063ddd7c8c98015f1234012984e647416d45` | 1 | 0 |
| `types_export.rs` | `66f922a596927fd26109f46839ffc6fe1cf567712cfd7bbc5808a7003e6d4f54` | 1 | 0 |
| `types_export.rs` | `7b050afca51303a13847904503940c48f221b2ca21e172425b247035271f9355` | 1 | 0 |
| `types_export.rs` | `7b9cda2c5de40cb4ff896a24dcfa0a27cccf39c102df5140940ba1678eea547c` | 1 | 0 |
| `types_export.rs` | `841070acf7ce66f7d1ee04fe605427310ad581ca11df3a7f3cb000ef1abada22` | 1 | 0 |
| `types_export.rs` | `8f452a5a8370177530ec5646de55eabedda2621b338bd5779e2cdd4e2b879814` | 1 | 0 |
| `types_export.rs` | `914b2878dc911237811f106ab58b4c1f1c8fcf0ce94e5d52fa3e7cf0ab8ff58e` | 1 | 0 |
| `types_export.rs` | `9fd7dac5e765dc30dca188d2626eb1dc7817a919bc94dad0d690ca10a6431c48` | 1 | 0 |
| `types_export.rs` | `a126aa715dab7c7551ee301b13d5f051d484cbddd7ef6546081f30d60fb33611` | 1 | 0 |
| `types_export.rs` | `a3dfee830e0319ea6e68f4a5275a0d733331ae1253f2f2155f0fff479ba83b57` | 1 | 0 |
| `types_export.rs` | `ab51346206fa2b552da11e43870e4ced0cd208bc12b550d0bf21bd353f1036f1` | 1 | 0 |
| `types_export.rs` | `ba01f2de3563623cdd0e71e213ebe75789102215bf57527cfa832dc940688528` | 1 | 0 |
| `types_export.rs` | `cb42e94fa141e558b0b569e0d6c32cdc6a4de4355732620d9aa43bc4f8ad33e6` | 4 | 0 |
| `types_export.rs` | `d2ab5e2d8dd35a4ffb29d571eca9a84ac42f2f322339fbca9145399ecdfaf7e7` | 1 | 0 |
| `types_export.rs` | `d2de901840c9db5ebb0f3c3708d42b621c394ada541dc66cd41373e39a3a8f1f` | 1 | 0 |
| `types_export.rs` | `d8a1c5bd97de880ed24bff88f17e1d57f2682e8e7e0e7845bf3f017837941472` | 1 | 0 |
| `types_export.rs` | `db26353279a099c2c97f32c4bedc3f6be8bea2469c16c562535de1ce6c882aeb` | 1 | 0 |
| `types_export.rs` | `ecf339f3d868cfaa722cb5fc128f1a8ef8f8f00d11d88fa23d9348b0714e657b` | 1 | 0 |
| `types_export.rs` | `ee3fc9b43a0cb0a7a3e4d1e5de01ea2885d7531d3409892bbb9d409922bf28b7` | 1 | 0 |
| `types_export.rs` | `f23a21015ad465f5e702ea7110fa901e4fbc95a1baebad7cda15df46a8bd36d2` | 1 | 0 |
| `types_export.rs` | `f31512f93b3c398cb4fae0a915fbd4e53b463ff26e84311b95552e6a4b201130` | 1 | 0 |

## Shared metadata reference constructors

After #1413 the inventory drops from 7,129 to 7,127. The two metadata model
adapters re-export the IR constructor for a resolved `xr:MDObjectRef`.
Counted lists use the same constructor. Each caller still decides which
kinds and explicit UUIDs it accepts. The two removed allowances cover the
old constructors. No new allowances are required.

| File | SHA-256 fingerprint | Before | After |
|---|---|---:|---:|
| `common.rs` | `f198fd0928b0d1fef52333770bb83cb499e1669459387b557cdd88279029e180` | 1 | 0 |
| `types.rs` | `2fffacf21f423a8efba2ebee53523ed2478a973dac3308eb72890b22457925f3` | 1 | 0 |

## Information register dimension links

The index checks `ChoiceParameterLinks` and `LinkByType` before reading a
dimension's `Master` flag. Both calls supply an information register as the
owner. The IR resolver looks up its four standard attributes in the schema.
The index still rejects unknown and noncanonical markers and keeps foreign
UUID paths in their raw form.

This removes 18 name checks and two UUID literals in `mssql_dump/mod.rs`,
including branches for owner families that cannot reach this index.
In `mssql_dump/refs.rs`, #1425 removed two repeated name checks while
indexing standalone child references. These 22 reductions take the
inventory from 7,127 to 7,105. The scanner and all other allowances are
unchanged.

| File | SHA-256 fingerprint | Before | After |
|---|---|---:|---:|
| `mod.rs` | `0153e4af209697c099b88bd6e77601868cbaa7eeebc060f9e1dd7aea9d6b0699` | 1 | 0 |
| `mod.rs` | `1960a2bfdd56da9de210dbc065d7f29c8c871dda763abb3b079e6a4b8f96d9fb` | 1 | 0 |
| `mod.rs` | `20a271adbf348a87199cc6741eb9aa05111cea39841b1b947b674bce8c1c8e86` | 1 | 0 |
| `mod.rs` | `297b9dd0ea95b6f1bc7850f1840591b8a633780a094dc3893de50fe1509ddb11` | 1 | 0 |
| `mod.rs` | `47a94f59570b96406fd9a293e6b68db658c2ad6e5141730c779c03d83cf1c2e7` | 1 | 0 |
| `mod.rs` | `5b18c2de4339b13a2a06a077d792101d4b47b972566a3f96c17a66b47f7db04b` | 1 | 0 |
| `mod.rs` | `5de1d6ed50b966afe79e50b21c1e7962152410a18607d3be1fceea8d47dd922a` | 1 | 0 |
| `mod.rs` | `62966e14d5283cc9f584821036d41472b83bf91df86b33550c2956e4a474ed84` | 1 | 0 |
| `mod.rs` | `72583ed72d30d1b63aba29bfa669fde5b7134f44460dbeceeceb767dc892695e` | 1 | 0 |
| `mod.rs` | `76679165e89e338187eebe14cca19592a0d2a7a7dc4ef1418b2a6f52bb0dd0b6` | 1 | 0 |
| `mod.rs` | `a340a7ac5e85386dbdd3a03ddadf61b2a4c42b7c8807da821954876157142d2a` | 1 | 0 |
| `mod.rs` | `a62bfd21f3f0dd022b8253eed421311767f960666342d4bc0f850f9b97313ce8` | 1 | 0 |
| `mod.rs` | `a7e158c815ae810e229eef69e94573b241804b58354251f61ab5aac9272b0cd4` | 1 | 0 |
| `mod.rs` | `a8e6ace9ffef4a39667ff1189ae3121c975de92d58d4390e688e4251294d2af6` | 1 | 0 |
| `mod.rs` | `a905f7c8d33b6a095bd5ccec29d749472c82acd758c31f987e2d84bb343c48c9` | 1 | 0 |
| `mod.rs` | `c5f81d91106a9082bc94075c37e27bb5f81048cfe779045b2934cf06c3e7dc0e` | 1 | 0 |
| `mod.rs` | `dfccd0c964182ca81373ec728ed91d2a1d0bbb4422304385c3070a2782d98e1d` | 1 | 0 |
| `mod.rs` | `fc74539b85a68a4bc5d5586052e7da0c3b0f4cd64824aff8796e3a46b33c1d90` | 1 | 0 |
| `mod.rs` | `117a1de4060a60a88f67f62a5af7faa8e96cbb1004ca4e0c11f7f9bdb635656f` | 1 | 0 |
| `mod.rs` | `5ef6202fd0a82fa8437b6f89769c4c1d6da2966ea5f3ffcf7692741c484eae6d` | 1 | 0 |
| `refs.rs` | `2e6bf9a5b3255c8b5faaace81051de0b52d5bae4b2b2c8ee66e50d73aba04514` | 1 | 0 |
| `refs.rs` | `3b72dcfe1ed71b47591f46b5f5f04fe676114c9de825fb59276926414150ed22` | 1 | 0 |
