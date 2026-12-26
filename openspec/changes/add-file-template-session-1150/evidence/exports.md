# File export snapshots, 2026-12-26

[Protocol, binary and inputs](../../../../docs/evidence/file-template-session.md).
Each fresh export contains 10 files. Sort by case-sensitive relative path
with forward slashes. Hash the concatenation of each UTF-8 path, a NUL
byte and the raw 32-byte SHA-256 digest of its file with SHA-256.
The probe embeds a different result path per run and the database
generations differ. Compare Template.txt bytes across runs.

| Build and route | Tree SHA-256 |
| --- | --- |
| 8.3.27.2214 CLI files | 1812889dfcd347f5e3d00295da2c67de912ab2c0051dd3516fff98b04d1f41ef |
| 8.5.1.1150 CLI files | b59e06a007aaf71c621939b5a59a45c47fdb0c6d27e30373cfae284529b3f2b8 |
| 8.5.1.1529 CLI files | 17c7fd179421d53121cf943ea0d49a9aea5fb93b8c3184b28f5ffee6e00a5e88 |
| 8.5.1.1150 editor | cfb1adaaa78265f0b1a7f04627bd7c742cfc05a64fccffd3bcd0d4a01b9c0bee |
| 8.5.1.1150 full import | dc06f791948cb14a576f4e527db313cf18f38ccdbcbae844ffd1d1f8f63be9dd |
