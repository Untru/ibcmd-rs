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

## Own executable validation

The immutable `iter` executable from commit
`e49331eccb3c92dcb4892893d72a449519346b2b` has SHA-256
`8232d246fff07a99c79834d275425a9be58082b5beac982e1510ca6d63da39af`.
Each run checks embedded build information and uses an empty candidate PATH
with native discovery variables removed. The initial and three successive
additive Catalog phases use own create, import, apply and export commands;
the final no-op repeat compares complete read-only row snapshots.

| Backend and control | Exact schema, name ledger and 16 service rows | Repeat |
|---|---:|---:|
| File 8.3.27.2214 | 4/4 | exact |
| File 8.5.1.1529, virgin ledger | 4/4 | exact |
| File 8.5.1.1529, populated ledger history | 4/4 | exact |
| PostgreSQL 8.3.27.2214 | 4/4 | exact |
| PostgreSQL 8.5.1.1529 | 4/4 | exact |

The File exports compare to canonical source, with only generated
`ConfigDumpInfo.xml` permitted to differ. PostgreSQL additionally compares
the actual application relation columns and index definitions with each
frozen native PostgreSQL phase. Two application rows per Catalog are seeded
before the adds; their stored values and identities survive each change,
the new variable-string field has the native empty default, and a value
written into the first added field survives the subsequent rebuild. The
native PostgreSQL rebuilt-row `_version` defaults to zero; records in
unrebuilt relations keep their version. Every PostgreSQL export has exact
inventory and bytes apart from generated `ConfigDumpInfo.xml`.

PostgreSQL requires explicit finalization of each retained recovery
generation before a subsequent structural apply. The control uses own
`postgres-config-finalize` with the generated recovery artifact, verifies
unchanged record values after each finalization, performs the final no-op
repeat before the last finalization, and drops both disposable test
databases. The unrestricted sequence without finalization remains an open
acceptance item (its actual second-add refusal is retained). Deletion and
general ledger cleanup are likewise not part of this own additive proof.

| Immutable own manifest | SHA-256 |
|---|---|
| File 2214 legacy | `85bb729f233d212df518dabc89aa2350a8ae97bdfff0e2507984455f61eda0b8` |
| File 1529 virgin | `919f2d7478e37ae6dfd31a2d7ce0b0b3699ad94782512ccefc16b37699e723b1` |
| File 1529 mature | `de807e4c15244ff7a4c9b5609ef83888e022eb8b2049bc4617c45d947924e035` |
| PostgreSQL 2214 | `4953e70019e4719505487586d6328e5985f232c14f9b5607f673bab41e512a89` |
| PostgreSQL 1529 | `6be54abab932fbbf7354f8241371fc37840d9cf5f7326dca3ac9a85a3869dc16` |

The permanent populated File regression, exact profile selection test,
283 config-apply tests (13 existing ignores), affected Clippy, physical
adapter policy and strict OpenSpec validation also passed for this commit.
