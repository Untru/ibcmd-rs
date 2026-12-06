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
the production change (`beff8e3e8`). Exact compiled candidate `fbb8a2d4c`,
SHA-256 `3af8c1aa6bad9b2c3775c656e29675333efa9a8def2286664aa99f00084b2577`,
passed the four filtered `bulk_stage_` Rust tests.

Live selected import after the fix succeeded on both profiles, with the
existing MSSQL four-row (body/root/version/versions) stage, no unselected
descriptor or unrelated row; generation/status/export and exact reset,
repeat reset and populated document fingerprints passed. Both combined
`create --import --apply` and `create --load --apply` produced the same
15-file export on both platforms. On 8.3.27.2214, restage, actual apply,
changed export and repeat also passed with exact document and SQL fingerprints.
On 8.5.1.1529, actual restaged apply refused the separately undeclared generic
`mssql.config.apply` capability; this is a distinct existing-route gap #906,
not collation. Do not claim complete 1529 lifecycle until that policy and
its typed portable module executor are independently proven.

Post-fix cycles removed and verified absence of nine SQL databases across
the initial assertion correction and the two profile lifecycle attempts
(16 MiB each, 18 MDF/LDF files), plus scratch roots of 153,353,068,
161,817,838 and 157,590,266 bytes. MSSQL D free returned to 33,263,304,704
bytes after each drop; F scratch copies were not retained. The live test
used explicitly authorized loopback per-invocation certificate trust and
an empty candidate PATH; no native tool or server setting change.
