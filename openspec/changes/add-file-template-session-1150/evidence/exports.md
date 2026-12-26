# File export snapshots, 2026-12-26

[Protocol, binary and inputs](../../../../docs/evidence/file-template-session.md).
Each fresh export contains 10 files. Sort by case-sensitive relative path
with forward slashes. Hash the concatenation of each UTF-8 path, a NUL
byte and the raw 32-byte SHA-256 digest of its file with SHA-256.
The probe embeds a different result path per run and the database
generations differ. Compare Template.txt bytes across runs.

| Build and route | Tree SHA-256 |
| --- | --- |
| 8.3.27.2214 CLI files | b37551e2dd852249835786ecfa2de9757dc0a476b539edf1f760154ad34531d4 |
| 8.5.1.1150 CLI files | 43ea95907b5f98c4972be5c285d23d8e2175956a49d9c9b16cb0fd939281b671 |
| 8.5.1.1529 CLI files | b9fd2ffa7b51930a07a87e376036951729ff95d6c1f207a95d07974b5565b3a1 |
| 8.5.1.1150 editor | bbbe1b6d2ff68495093dba33013bd9b4f5b9661697de64ce0bc398d1425faf5a |
| 8.5.1.1150 full import | a7a91aadf8ebce99a1afbe2786093b2bc85ef3bb4a06af45d085afa7a416ff80 |
