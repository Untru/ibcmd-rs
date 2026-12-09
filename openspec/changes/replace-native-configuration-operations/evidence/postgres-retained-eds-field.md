# PostgreSQL retained ExternalDataSource Table Field evidence

Two compact PostgreSQL witnesses were reconstructed from checked physical row snapshots of the generated nested EDS cohort. Each stage includes just one changed Table descriptor and equivalent copies of the other source descriptors. The historical run renews the creation clocks of 30 byte-equivalent Config rows when promoting the full stage. The reference receipts bind the previous owner, its exact postimage and the 29 files of the synthetic append case. The core row sets are compared against the archived inputs after restoration.

The earlier own binary from `d4b50a2099e040aae29e5a685a76201b3c03aa2c` refused both equivalent stages before mutation. The first candidate `f43579a9fdd93091a319ebc046d0029ebf1d8b89`, Windows binary SHA-256 `e1c0a836fc350502b46dad86e761c9e8bba2148ad1a762951ad6ed1f0594c514`, applied both stages through the public `infobase config apply` command with empty `PATH`. A case with an additional deletion failed and left its complete SQL state exact. Both successful runs produced 29 identical exported files, the exact logical EDB owner content and unchanged remaining EDB records, schema and table identities. A settled repeat left the full observed state exact.

| Build | Earlier refusal receipt SHA-256 | First publication and mixed-deletion refusal receipt SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | `97bde9ad07327b6583cd9b280463fe26d70470b980315003bab1fb86935c2f16` | `724af9875b6ebfc87c73e6ae788c205e00bb603368b21795c01aa1350fb41196` |
| 8.5.1.1529 | `d5d0302f5809551de09b6162a4e89b7b4d77c00cb67654e97a5983babe052af7` | `81056c1775af58a7040f73b191a8319dac49c7b0f74c5cf9b8440ed411768971` |

Both disposable databases, their tablespaces and copied test files were removed and their absence checked immediately after each case. The initial compilation and publication of the full nested EDS source cohort remain separate from this retained-stage evidence.
