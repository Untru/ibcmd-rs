# File export snapshots, 2026-12-27

[Protocol, binary and inputs](../../../../docs/evidence/file-template-session.md).
Each fresh export contains 10 files. Sort by case-sensitive relative path
with forward slashes. Hash the concatenation of each UTF-8 path, a NUL
byte and the raw 32-byte SHA-256 digest of its file with SHA-256.
The probe embeds a different result path per run and the database
generations differ. Compare Template.txt bytes across runs.

| Build and route | Tree SHA-256 |
| --- | --- |
| 8.3.27.2214 CLI files | c0186b987453df42a2b8abe3d819904517944529dc1061b5f2db3c361161c390 |
| 8.5.1.1150 CLI files | dadee6049b9344d187b052fd50767feefeac21beac39091dbc5e9d697cc1a1a1 |
| 8.5.1.1529 CLI files | d85b64b2370a1ecdeb8bea94849a3495a835351b7a7f08d92a1107a185bd1224 |
| 8.5.1.1150 editor | 61474aec8353b1edc17b9382026bb4ec411563a324d86579feef3a3e34261aa0 |
| 8.5.1.1150 full import | d08c41043b6846216e52e0400bd041467683f44b01d987afb9dc836936ddda66 |
