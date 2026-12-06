# MSSQL cross-collation selected stage (#904)

On SQL Server 17.0.1155.3, exact #899 code (`84ad6eee2`, candidate SHA-256
`80538392c2aab644ab2a6fb6e32260eb0c56782bc63f87d8e5323adf988ef176`),
an own-created 8.3.27.2214 lab completed XML import, first apply,
prepared/default and active CF save, new CF create/apply and matching
15-file export. On a seeded ordinary document, settled repair and the
wrong-owner selected import left complete configuration/schema and record
fingerprints unchanged. The valid selected-module import failed with SQL
Server error 468: `Cyrillic_General_CI_AS` vs `Latin1_General_CI_AS` equality
in the existing bulk tempdb staging apply. This join predates #899.

Both owned databases (16 MiB each), four MDF/LDF files, the bulk stage in
tempdb and the 148,984,835-byte F scratch were verified absent after failure.
SQL Server trust was explicitly opted in for this local lab command only;
no server or Windows configuration was changed, no native executable run.

An independent tiny session-local SQL control reproduced error 468 for the
old join. The binary identifier comparison with `DATALENGTH` bound to the
same real name in both existence and attribute joins, rejecting case and
trailing-space aliases (one exact match, two rejected aliases); both owned
session tables were dropped and independently verified absent. D free
before/after 33,263,304,704 bytes. The generator regression was added before
the production change (`beff8e3e8`). Final compiled CLI and complete live
both-profile lifecycle reruns are required, not implied by the SQL control.
