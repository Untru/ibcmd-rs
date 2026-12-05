# Own PostgreSQL extension-property replay harness — 2026-12-05

`tools/own-extension-update-pg.py` is an opt-in test for the existing
`7-extension-update` local, settled, active-registry scope. It does not
implement extension creation, deletion, a data-separation transition, remote
or authenticated operation, or MSSQL replay. It uses only the sealed
`ibcmd-rs` CLI for configuration operations and the existing owned-database
custody helper for the PostgreSQL laboratory. There are no native invocations.

The pinned native SQL inventory control is **after** the native combined
property update, not an independent SQL before/after mutation pair. The
frozen source is the exact original control documented in
[native extension update evidence](native-extension-update-20261203.md).
The runner verifies its run-index digest, both profile manifest digests,
each consumed stdout/stderr digest, full snapshot digest, and independent
registry-row census. All three exact registry rows and nine original CAS
records are restored into a fresh, compact, owned PostgreSQL core; every
record is individually checked for its SHA-1, size, attributes, part framing
and complete deflate stream. The three active CAS manifests bind both
referenced packed bodies apiece and the exact 80327 or 80501 profile; all
nine records are reachable. The envelope's opaque metadata UUID is distinct
from the CAS configuration identity and is not rewritten. The registry's
actual packed digest binds it to its manifest.

The exact fresh-core seed readback must differ only in those two relations.
The six actual CLI update steps toggle unsafe-action protection, safe mode,
active, Unicode/quoted ASCII profile names and distributed-use, in that
order. The selected PostgreSQL epoch advances 3→9 and the inner previous
stamp carries each exact previous physical epoch. Clear is a seventh own
transition to 10; repeat and same scope are own no-ops. Every postimage is
checked against the independently projected selected row and all other
registry, CAS, core/application/security rows and catalog facts. Query output
is checked against the frozen native baseline with only the selected printed
property changed. Native repeat and clear are not measured; they are own
semantics, not new native parity claims.

Rejected requests cover unknown name, unsupported scope, duplicate flag and
invalid flag; only the exact parser/runtime diagnostics count, including
acknowledged rollback for runtime refusals. An unrelated error is not a
successful negative control. A separate disposable control inserts exactly one next-registry
record; another temporarily omits exactly one selected active CAS root.
Both prove refusal and full snapshot nonmutation, then restore their original
raw preimage. Production scope/epoch/CAS/transaction guards are not bypassed
or modified. Historical MSSQL JSON inserts would allocate new engine
rowversions rather than preserve the frozen physical epoch; there is no MSSQL
route in this harness and no artificial counter/stamp changes.

Both actual profiles use the inherited strict preflight: a unique owned
database in the known F laboratory, explicit template0/pg_default, checked
cluster/tablespace paths and OID, `PATH` empty for the sealed executable, and
20 GiB reserve plus a conservative 3 GiB peak. The seed and negative controls
are limited to that new database. The inserting transaction checks its own
`standard_conforming_strings` setting. Complete snapshots are compared in
memory; exact snapshot and partial-save paths are reserved before capture
and inventoried, hashed and removed in `finally` even on capture failure.
An unproved or blocked path is recorded and never retried as a broader
cleanup. Only hashes, compact receipts and command logs remain. The `finally` owner
cleans scratch/database, verifies absence and records free space before any
next case. Frozen receipts are revalidated after cleanup. A failure or
unconfirmed cleanup stops the queue. No live SQL, native executable or Cargo
invocation is part of the offline verification below.

```text
python -B tools/own-extension-update-pg.py --binary <sealed-ibcmd-rs.exe> --binary-sha256 <sha256> --commit <git-commit> --execute --confirm-owned-targets
```

Omit `--execute` for read-only preflight, or select one exact platform via
`--profile 8.3.27.2214` / `--profile 8.5.1.1529`. Schedule actual execution only
when the SQL lab lane is free. The only raw inputs remain in the pre-existing
read-only F-lab synthetic control; no private data or raw blobs are committed.

## Offline verification

`python -B tools/test-own-extension-update-pg.py`: test-first failed with
`FileNotFoundError` for the absent runner; the expanded pending/missing-CAS
test also failed before its exact control verifier existed. Initial 7/7 pass.
Independent static review added failing-first cases for an escaped snapshot
on capture/postcheck failure and for missing exact refusal and transaction
setting validators (2 failures, 2 errors before correction). Final 12/12
pass, also covering a blocked cleanup and a preexisting path refusal.
Tests cover both profiles, source parser framing, omitted/corrupt CAS,
wrong format, unsupported scope/epoch, exact selected byte transition,
unrelated row/catalog drift, Unicode/ASCII/empty encoding, query property
replacement, seed equality, exact no-op/refusal and both physical control
censuses. The original frozen controls were also read directly without
creating any database: 3/3 registry and 9/9 CAS records for each build,
including both complete manifest graphs; immutable run-index SHA-256
`dae62000f0dcf34a94ea5c2e9e45fde85c2f5a2ad1da3b27127e89ed97967f97` verified.

Actual own live SQL acceptance remains open until the completed per-profile
manifests, exact row/census transitions and cleanup readback exist. Neither
live native equivalence nor live SQL execution is asserted by this document.
## Actual own-only PostgreSQL replay (2026-12-05)

Clean sealed `b958f5af57670f8aa6c01e89a2a8640b858504c5`, SHA-256
`f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`,
and independently reviewed runner `d21fef7c3bd0d8738a371f2fadeb9dc0555b7291ea8c492f5446092e5c9dafb1`
passed both full settled local PostgreSQL cases. Each verified seven actual
property changes, two exact noops, all six diagnostic-bound refusals and
restoration of the two physical controls; the other registry/CAS rows,
catalog and scope remained exact. Both full manifests have success=true,
native_invocations=0; this is own replay against immutable native preimages,
not an independently measured same-stage native SQL mutation pair.

| Profile | Directory / manifest.json | Manifest SHA-256 | Case SHA-256 |
| --- | --- | --- | --- |
| 8.3.27.2214 | `own-extension-update-pg-0de4f4eb5d8a488e983f036058ce6f44` | `57c9fe0b78dd4366739493257df8e85f5a10e28cf299b23c76936a73bde05224` | `07bedbd693a8ea0520dbafadf22ab9afc30a5e9abbd2d2b7eca15796baf80be3` |
| 8.5.1.1529 | `own-extension-update-pg-7f2fcfa67a084b42bb01f9da0a75dd11` | `21039c06816d809487ecef8c19855e5e7e525d34d8b9a7f04b1cf8f7107a3001` | `484b52e23a96f63d6b7a83dfb868bdd00538894063e9c2289f73bffff6fe732e` |

65.19s and 73.78s; the owned 10,753,727 and 10,745,535-byte databases
were dropped, physical paths and temporary dirs verified absent, all 29
cycle cleanups in each case removed 17,327,031 and 17,332,015 bytes,
final scratch complete and zero disposable residue. MSSQL's missing
restorable measured physical rowversion preimage (without rewriting stamps)
and independent native repeat/profile-clear differences remain open.
