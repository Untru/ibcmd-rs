# Exact-build portable Catalog name allocation (2026-12-03)

The shared first-publication planner and native File/MSSQL measurements
established reservations in the existing ledger. PostgreSQL references
independently replayed the same two-Catalog clean-room configurations
with native `config import` and `config apply --dynamic=disable --force`
on the isolated disposable PostgreSQL test server, after own empty database
initialization; each compared the complete `DBNames`, `DBSchema` and all
16 `.si` rows against the same-platform native File reference.

| Native platform | Initial | B field 1 | B field 2 | A field 1 | Delete B field 1 | New B field after deletion |
|---|---:|---:|---:|---:|---:|---:|
| 8.3.27.2214 | exact | exact | exact | exact | exact | exact |
| 8.5.1.1529 | exact | exact | exact | exact | exact | exact |

Both native reference databases completed no-op repeat and were dropped.
The immutable PostgreSQL reference receipt SHA-256 hashes are
`739f2faa9157bae8ab5560de4f900c19b77cd3c6ea009153f9cc22f93a224b1b`
(2214) and `6bec8d89dbfc71800f24d107cb2547e2d52bbb2ee53086dc86e236d3d0f5d55b`
(1529).

Before the change, the own File CLI with explicit 8.5.1.1529 succeeded
through initial apply and import of the first added field, then published
the wrong ledger number. Initial schema, names and 16 caches all matched;
the addition diverged on both `DBNames` and `DBSchema` (16/17 names and
cache rows equal). RED receipt SHA-256
`e9ec552411c00a839a04ccb5a70b5c2cb46e61539571ba283d9de7f3933201ea`,
binary `24ad63dc92303be1a1f66e0ac45362da4853c95d`, exact embedded commit.

The frozen controls' generated source initially used inline whitespace
between XML elements. The previous strict overlay verifier refused the
representation. The test derives canonical XML using own export of immutable
native postimages in disposable File copies, compares tree and XML semantics
to the original controls (only structural whitespace and the generated
`ConfigDumpInfo.xml` file differ), and retains all unchanged original hashes.
It uses normal verified candidate import and never disables verification.

The exact CLI platform selection is now retained separately from the coarse
XML family. The File and PostgreSQL adapters pass that policy through their
source-bound portable change context to the same typed restructuring plan as
MSSQL. For operations allocating names, the exact 1529 policy requires the
validated, observed Catalog ledger and covers the measured own variable-string
addition. Other unmeasured new-name transitions are refused; historical
cleanup is still an explicit open operation. Family-only calls preserve the
legacy policy, and 2214/1150 are unchanged. Operations that do not allocate
new names retain the prior verified planner behavior; this does not assert
complete native parity for those operations under 1529.
