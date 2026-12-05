# Own MSSQL extension bundle — cross-backend synthetic read control

This harness consumes the exact successful PostgreSQL post-update graph
in a unique disposable MSSQL base. It is **not native raw-row, rowversion,
signature, licensing, or native XML byte parity**. The two profiles are
8.3.27.2214 and 8.5.1.1529. The original native SQL raw snapshots are no
longer retained; do not manufacture a native postimage or epoch.

The producer ran the ordinary own `extension update
--used-in-distributed-infobase=no` on its independently captured synthetic
PG witness. The transferred artifact contains only three actual local
registry rows and nine actual CAS rows, plus exact successful case, graph,
snapshot and update proofs. `own-mssql-extension-bundle.py` binds the
producer's sealed candidate SHA/commit, supplied transfer SHA, profile,
immutable frozen witness, exact selected-property transition and complete
unchanged CAS/unrelated registry data. It verifies the actual transfer;
it never generates a seed from an expected edited envelope. The producer
owns the exact raw artifact and removes it after terminal consumption.

The harness uses the existing strict owned SQL physical custody, full census,
create/drop and scratch guards. The separate `own-mssql-extension-bundle-seed.ps1`
accepts only the pinned compact transfer via STDIN, invokes ordinary
integrated-authentication local SQL Server, and revalidates DB name/id/date,
physical files, ordinary metadata permission, empty graph relations,
settled date offset, no other sessions and no unclassified trigger/RLS in
one ordinary transaction. Every INSERT uses typed parameters. Existing
opaque bytes are consumed **verbatim**; the actual SQL Server YearOffset
maps date storage only. `_Version` is deliberately omitted so SQL Server
allocates its own rowversion. The script never alters permissions, signing,
licensing, authentication, tenant material or any unrelated relation. No
claim is made that the resulting registry epoch matches a native app.

The candidate creates the empty main base. Verify `config data-separation
list` succeeds with empty stdout and leaves full census exact. Then seed
the three/nine graph and verify full independent row/catalog census differs
only in the two expected tables, complete physical values match the
projection and actual generated rowversions are nonzero and distinct.
Export `config export all-extensions` with the sealed candidate, `PATH`
empty and explicit exact platform. Independently validate every one of the
three named child XML trees, all IDs/defaults/properties and exact
ConfigDumpInfo CAS versions using the frozen descriptor expectation from
`own-pg-named-extension-export.py`. The 27 output is absent initially; the
85 output is an existing empty directory. Exact occupied-destination and
wrong-dialect refusals must not publish any tree or change the full database
census. The dialect mismatch uses the confirmed SQL rollback diagnostic,
not an artificially corrupted DB. No underlying application data are
claimed because this is a deliberately empty-base synthetic control.

Each snapshot and each output uses exact reserved paths, identity/census
checks and `finally` cleanup; output identities from the verified tree are
retained through the process guard and actual removal. Surprise stages,
unbound/replaced or blocked output are accounted and never re-adopted or
deleted through a parent sweep. Drop exact owned database, verify its
absence and clean scratch after each profile, even on failure. No second
profile is launched automatically on an unconfirmed cleanup.

Reproduction — one profile per authorized slot. Default omits all SQL and
filesystem writes (checks exact binary and immutable graph only):

```powershell
python -B tools/own-mssql-extension-bundle.py `
  --binary '<sealed candidate>' --binary-sha256 '<64 hex>' --commit '<40 hex>' `
  --sqlcmd '<approved local sqlcmd.exe>' --profile 8.3.27.2214 `
  --graph '<producer F-lab cross-backend-graph.json>' --graph-sha256 '<64 hex>'
```

Only with authorized SQL lane and own disposable-target confirmation append
`--execute --confirm-owned-targets`. Do not repeat a permission/security
refusal or change access. The producer's exact artifact is retained until
the runner records final cleanup and graph revalidation.

Offline RED (`python -B tools/test-own-mssql-extension-bundle.py`) missing
runner module; GREEN: 4/4 in-memory tests. They bind both independent
frozen profile witnesses and reject altered transfer graph/peer/receipt,
wrong commit/SHA, nonlocal flags, invalid dates/offset, duplicate server
rowversions, changed physical CAS/registry and unrelated rows or catalog.
PowerShell parser 0 errors; in-memory typed SqlCommand parameters verified
binary(16), date conversion and decimal precision (no connection). Both
actual producer transfer artifacts independently pass the read-only graph
validator. No SQL, candidate config operation, native tool, Cargo or
temporary graph copy was run while preparing this harness. Final offline
test free-space samples in bytes: C 39,522,963,456 → 39,523,065,856;
E 344,125,968,384 → 344,117,354,496; F 261,815,595,008 unchanged. Other
parallel agents use the shared disks. Bytecode caches absent; only the
source worktree and producer's explicitly retained tiny artifacts remain.
Follow-up: 6/6 offline tests, including transfer identity and a separate
`--empty-only` mode that requires no graph and never invokes the seed helper.
The two populated 27 attempts stopped at a host authorization restriction
in the test setup PowerShell file; all databases and scratch were removed.
Do not change execution policy or use an alternative route to execute the
blocked helper. The independent empty-only controls passed on both profiles
using only own-created empty databases. See the
[sealed matrix and receipts](task7-bundle-and-separators-20261205.md).
