# Short CF inventories on 8.5.1 and 8.5.4 (#1646)

## Input and commands

The public 8.3.27.2214 coverage set `corpus-reference-network` has 21
pairs in `versions`, including the unnamed generation. The stand script
decoded `configuration.cf.b64`, inflated the final Format16 `versions`
payload, changed the count from 21 to 10 and retained every pair. It used
raw DEFLATE level 9 and updated both lengths in the last page header.
The nil control kept count 21 and replaced the last 11 UUID values with
zero UUIDs. Count 1 leaves just the generation in the counted prefix.

| CF | SHA-256 |
|---|---|
| Original | `60f91f1d3473916874396326abd79daf58b4c0bb1ebd6c1749c210914f45b3af` |
| Count 10 | `8d2ba084d387f8665011d9ff04f9610b5052273cad6aadea70a9ab737d8bbb20` |
| Nil control | `ae6b150dd89e568cc8190bd19f3e19617200f021e7f773eea1549290c922a873` |
| Count 1 | `7c95dba9f30205b7136e196f23a3d73d458b869c94dce3623d1d2187109ba549` |

Each native run used fresh file and work directories. Both commands
returned 0 in every run.

```text
ibcmd infobase create --create-database --locale=ru_RU --load=<cf> --apply --force --db-path=<db> --data=<work>
ibcmd infobase config export <xml> --db-path=<db> --data=<work>
```

| Native ibcmd | Executable SHA-256 |
|---|---|
| 8.5.1.1621 | `067a263a70f23dee83dc3e638f29e5ead8ab22fbd4b835cf0eee51e5a91e738a` |
| 8.5.4.2145 | `a42c998bcae0afa57c0a789ee1c38fe06d412426b6e7d58ec4f78823a05a8e98` |

## Native results

All inventories list 20 top-level rows and retain the catalog's nested
attribute. Each tree has 21 files. The tree digest hashes the UTF-8
concatenation of lowercase file SHA-256, two spaces, slash-relative path
and LF in path order.

| Build and input | Stamped | ConfigDumpInfo.xml SHA-256 | Tree SHA-256 |
|---|---:|---|---|
| 8.5.1.1621 count 10 and nil control | 9 | `d0b20725354483886b3be0f80b0b1466cd01665397058a80d3bdd4294394fe50` | `f4ef55e7053ecd08a9e36a74a81fa9670db22b83ac6d6be78333e928c5c0519d` |
| 8.5.4.2145 count 10 twice and nil control | 20 | `78cdf7e2a83c108194fd12e9e30e0efe9afa529c9f98adf2e34e6a532e43067d` | `8f33241f1f56f90be1a5d03497745a72ade4d19b42feb6e411d0e576f675aa69` |
| 8.5.4.2145 original | 20 | `943915b80dab56651c227aa2e51d830086cc11da0c62e290518d737ecebbc506` | `53923be26e29c1db0e2945d8122281a38cec90a7c77a2293e88ecbb07e84ddb6` |
| 8.5.4.2145 count 1 | 20 | `d74599471a121a891769b7404e55f09b78610c3f1d805403992e301b5c487181` | `7950c9c946fb92885a3cd71b94e6ff25db04590c30909de767d2a5af3b2df2e2` |

On 8.5.1 the 11 rows beyond the count lack `configVersion`. On 8.5.4
the same 11 stamps differ from the full-count control. All 11 match the
first 16 bytes of the object-store blob ID followed by four zero bytes.
With count 1 the same calculation matched all 20 rows. For the inflated
row bytes `body`, the check was

```python
oid = hashlib.sha1(b"blob %d\0" % len(body) + body).hexdigest()
assert stamp == oid[:32] + "00000000"
```

## Fresh XML import

On 8.3.27.2214 and 8.5.1.1621, adding an unstamped top-level catalog
`.Help` entry (suffix `.1`) without a help file to the count-10 export,
then substituting `--import=<xml>` for `--load=<cf>` in a fresh database,
gave 20 rows again. Both imports omitted the added row. The offline audit
can still reconstruct the empty help bytes for comparison with stored rows.

These are native measurements only. The regression in
`tests/coverage_corpus.rs` repacks the same logical rows as Format15 and
pins the XML hashes. No local ibcmd-rs build or test ran for this change.
