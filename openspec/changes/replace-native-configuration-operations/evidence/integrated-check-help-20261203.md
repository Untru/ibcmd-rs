# Integrated check and retained Help on both builds (2026-12-03)

The product candidate was built from `7df5204d1453f1bebde31233630c31ba4a9e444b`
with `cargo build --locked --profile iter`, explicit `IBCMD_BUILD_COMMIT` and
`IBCMD_BUILD_DIRTY=false`. Its SHA-256 was
`206e50b7769b38eb435399f495c1b075e133fe9c3abce0b5fc231211a271f8fc`.
The build-info command reported that exact clean commit.

## Read-only check

On File, the frozen native controls (32 successes and 16 expected refusals)
were replayed with `infobase config check`, including the combined Coverage
configurations on 8.3.27.2214 and 8.5.1.1529. All **48/48** exit expectations
matched and all 48 file preimages were unchanged. Run index SHA-256:
`46fd275d09bb6906070003ba8040ea432e0632f81a1a182ae99856c45717399e`.

The product-only create/import/apply/repeat chain on both builds and all three
backends (File, PostgreSQL, SQL Server) completed **6/6** runs. The four check
calls per chain (created, staged, applied, repeated) gave **24/24** successful
read-only comparisons with unchanged full snapshot fingerprints (File also
unchanged as a complete byte stream). The 17 measured service cache, DBNames,
DBSchema and EDB owner/vector facts were checked. Run index SHA-256:
`ebd07d028f3f16befdc85fcbeb29abb31453548c9be80a11aa442ef8edaf2fce`.
These live SQL controls are positive controls, not a negative matrix or a
proof of all metadata families or extension check routes.

## Retained dynamic Help

Twenty independently created product-only chains ran `infobase config
apply` in the measured first, same-file, other-file, staged-fold and empty-fold
states for File and PostgreSQL on the two builds. All **20/20** completed;
the 16 nonempty routes passed exact repeat and recovery checks, and the four
empty routes were no-ops. The runs use generated small fixtures, not client
configuration trees. Sorted immutable per-case manifest SHA-256 values:

| Profile / backend | empty-fold | first | second-same | staged-fold | third-other |
|---|---|---|---|---|---|
| 27 / File | `5af51864aeee9673da18c53287e3715bfe669a875a71eb434c00fc55ea2f1a2c` | `664411f75378b2992c97f0a6aa6631f5eb7efc459d4563f89caaefc52e8032a0` | `c99dbec9094909e0db98542e7b8a455b067e7e3fe82b46c49d4c940e32f1cedf` | `2adb83ce8ae765d7f2c433113b822f12ac728c425084c2f9b155796fd8fc00bb` | `07eea5da44c5c81137d8e784995ae2ea20e26f66fe7bfd54a178bcf1f5d1c9ef` |
| 27 / PostgreSQL | `d31c400936302d2e865674cffe1e7536bdd84287c71f272e5586ce5d9c535e59` | `7e45ac3d4b12e11bcd972e352fbdffbefd67336c1897beef6649d5639bf69a50` | `67bc5c0c667a77b066c696f955cbd37bc02f452d9031556729acd64763a29690` | `40bb362e8679b7f3498290ea6c7c5d91e5cd54f591e8c983b31bd8dd09088921` | `fab55738d366c857d4f988b1b0a270f501982f2b2307e05b2c2fb079788b8374` |
| 85 / File | `31e0e0033fa8261cd64a46ae261e30a9131345a52a8e6f0c651b8ff8dda910d3` | `a4257cd988f6872de0a3e187cc316f85723473e0cf2809ffead3ba283bd96c83` | `2eb03af65eadcb3298faa5a7bea746ab20d9037aaf5f1063a00c68848c7afe61` | `ac5d644963a356acb6a630a3e21a77d36a98c8a6e16b67549f0c0875359a404c` | `4df1dbeb30774728abf7d4c1fb800222f8282f35597ac5e6714b63ce1aa003b7` |
| 85 / PostgreSQL | `d75a7e9980123450623befd554df6afeed332e9137b261633b95562704b3565e` | `2af94fcf800a70a998b4a013b30e8058613fc3822c975efe6c3f53ad7869197a` | `f5f8f7b6015c92d330d69945f666bba159ec37b199639fc26cbe9a47c0e8bd72` | `71ebc3a80e46cd61554646cd70aef1b5f27dfcb8de23f307601c5ee17f34a9a0` | `ce74bc6d7f086497d05bbf7d4216bbcfe90eaede7b43efc8dafee3c662976320` |

The corresponding ten MSSQL runs are covered in the preceding Help evidence.
This seals the integrated Help increment, not the complete dynamic family
matrix or #817.
