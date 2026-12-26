# File export snapshots, 2026-12-26

[Protocol, binary and inputs](../../../../docs/evidence/file-template-session.md).
Each fresh export contains 10 files. Sort by case-sensitive relative path
with forward slashes. Hash the concatenation of each UTF-8 path, a NUL
byte and the raw 32-byte SHA-256 digest of its file with SHA-256.
The probe embeds a different result path per run and the database
generations differ. Compare Template.txt bytes across runs.

| Build and route | Tree SHA-256 |
| --- | --- |
| 8.3.27.2214 CLI files | 46b80c728699799a4c17abd55b9ef6034051719fcb5a35aa7198fba88f83b73b |
| 8.5.1.1150 CLI files | 85c9ce8af4486376541fb55561713c470e64b55d52b27c9a93a92f1d08dfdb34 |
| 8.5.1.1529 CLI files | 314837f31386485c721383f485fcd1eeb7defe30a7584e9d01021078231f7619 |
| 8.5.1.1150 editor | 29825cd50c450d39662f4383b8494cbe3fcb3cf8244c4117166c8be8bec3c73a |
| 8.5.1.1150 full import | a849b9ec66330515525097dbe5609a5db4e9cd8468508d7d3067fcf8d57377a8 |
