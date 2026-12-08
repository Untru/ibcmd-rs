# File Catalog reference addition on 8.3.27.2214 and 8.5.1.1529

The replay exercised one new unindexed own attribute on an existing
ordinary Catalog. Each build covered a self-reference and a reference
to a second retained Catalog. It carried the proof for these two
reference shapes from #821 `10ea581714a` and `b0137971e`.

- The allocator regression initially failed before File publication
  because the File adapter treated a reference as a primitive type.
  The fixed snapshot suite passed 20 cases, including preservation of
  populated records, indexes, descriptor identities and empty new
  references, recovery and refusal of duplicate reference bindings.
- The allocator's focused unit test passed. It accepts the actual
  reference only when the stored table agrees and rejects a Boolean
  with the correct attribute UUID and a reference with a wrong table.
- The Windows binary built from `0c9a6a96e7d29` with
  `cargo build --locked -p ibcmd-rs --bin ibcmd-rs --no-default-features`.
  All four synthetic File cases passed with PATH empty. Each case used
  `ibcmd-rs infobase config import`, `config apply` and `config export`.
  The authored and exported sources matched byte-for-byte. The
  ConfigDumpInfo identity census gained exactly the new attribute
  identity and retained all prior identities.
- The backup matched the staged file byte-for-byte, reapplying the
  settled database preserved its bytes, and applying a fresh copy of
  the backup reproduced the exact published sources and identity
  census. All four disposable File scopes were deleted and verified
  absent.

The physical-adapter policy guard passed against the existing baseline.
The live binary SHA-256 was
`25d7e18752e8d0cfd08dc555374dcccc1e30f04b6415724f1764d6be532f9825`.
