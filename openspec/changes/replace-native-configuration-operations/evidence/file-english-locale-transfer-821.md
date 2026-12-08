# File en_US extraction from #821

The clean-room seed and Latin weights originate in
[1f035bfd0](https://github.com/Untru/ibcmd-rs/commit/1f035bfd0).
The source evidence reports 20,486 independently measured native service
keys and 544 ordinary index record/key entries from native restructuring
on the two measured profiles.
[Original measurements](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/file-english-locale.md).

On master `001db85ac91a1157e5709292eedb4bb6971a0bd6`, the new creator
regression compiled and failed at the physical root assertion.
Explicit en_US created an en_US_POSIX root. The disposable database was
removed. The seed's compressed and raw SHA-256 values match the original.

The same root test passed after transfer, verifying both File profiles,
locale.inf and service indexes. The FileDB suite also checks the preserved
locale, true stored records and complete index after a measured-alphabet
CONFIGSAVE write, with exact original bytes in the backup.

| Check | Result |
| --- | --- |
| FileDB tests | 81 passed |
| Creator tests | 3 passed |
| FileDB Clippy all targets with `-D warnings` | Passed |
| Strict OpenSpec and physical-adapter policy | Passed |
| Public CLI create, XML import, apply, export and byte-identical apply repeat | 2/2, 8.3.27.2214 and 8.5.1.1529 |

The CLI ran with empty PATH on exact production commit
`207ecd8c333e473f3efe2667b7bb55ef7d74027b`, tree
`8a81ea5a91eca8577880fcee74466289b504e66c`, executable SHA-256
`b4de7b266fbc99c0a6b56555904413e985b8972f2c780e2bb7ed4ba319cff380`.
The exported descriptor identity and language matched each tracked input.
The two disposable CLI directories, totaling 13,935,222 bytes, were
verified absent after the runs.
