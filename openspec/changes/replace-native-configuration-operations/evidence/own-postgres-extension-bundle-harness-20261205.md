# PostgreSQL own all-extension export harness (#817)

This is a small own-only replay, not a new native oracle. The separately
captured SQL graphs and original complete descriptor identities from the
named-export witness are unchanged. A native XML tree and a native bundle
format oracle are not available for these exact identities; no native byte
parity or bundle-import acceptance is inferred.

`tools/own-pg-extension-bundle.py` binds the reviewed named-export, property
update and custody runner hashes. Its dry run reads the sealed candidate
identity and both frozen graph witnesses; no database or scratch is created.
Each executed profile needs one fresh, uniquely named F-lab PostgreSQL
database and normal configured local PostgreSQL permission only. It refuses
unbound storage/tablespaces, reused identities, occupied targets and unsafe
scratch. Before mutation it checks the settled empty database. Only the
exact synthetic registry and CAS graphs are seeded; no user, tenant,
licensing, authentication or other application/security rows are seeded.

## Planned positive and refusal controls, per exact profile

- Empty `config data-separation list`: stdout/stderr empty, exit 0, full
  SQL row/catalog snapshot unchanged. This proves only the empty separator
  control; nonempty SQL metadata and native stdout parity remain distinct.
- Publish a completely empty extension bundle from the same empty base.
- Refuse a complete bundle while one original registry entry has its
  captured distributed-use flag. No publication or SQL state change.
- Use the public own extension-property update to clear that flag; verify
  the exact typed transition and preserve the selected inactive use flag.
- Export three admitted extensions into an absent and an existing empty
  destination independently. Require exact child names and per-child
  complete source membership, logical IDs, CAS hashes, contained IDs,
  descriptor properties and ConfigDumpInfo identities using the frozen
  named-export validator. Require both resulting tree digests equal.
- Refuse an occupied output and preserve its identity and sentinel bytes.
- Remove exactly one unshared Role descriptor CAS row from the last
  observed registry peer's otherwise intact graph. Require the observed
  production registry projection order before each control remains the
  same, and require the exact contextual missing-CAS diagnostic. Both an
  absent and an identified empty destination remain unmodified. The SQL
  projection has no `ORDER BY`; its observed order is not an ordering
  contract or instrumentation proving two earlier renders. The independent
  writer-level late-failure regression remains the stronger ordering proof.
- Restore exactly the removed synthetic CAS row, require the full original
  SQL snapshot, and require the replay bundle to equal both earlier trees.

Every control compares complete SQL snapshots including catalog/security
scope facts and removes snapshot scratch immediately. Output identity is
bound only after exact hierarchy/semantic admission; unknown/replaced paths
are recorded as blocked rather than adopted or broadly pruned. The inherited
cleanup guard checks the exact database OID, physical directory, no sessions,
drop and absence; all disposable paths must be disposed between cases.

## Optional bounded cross-backend handoff

`--retain-cross-backend-graph` explicitly permits just the three actual
synthetic registry rows and nine actual CAS rows observed **after** the
legitimate own PostgreSQL property update. It is emitted only after the
whole case succeeds and the temporary database/scratch cleanup is verified.
The transfer binds the sealed binary/profile, frozen witness and seed,
update proof, post-update snapshot and catalog scope hashes, and exact
graph proof. Its byte count, file/parent identities, SHA-256 and purpose
are recorded. The consumer must verify these and the raw preserved graph
before any read-only MSSQL replay. No original MSSQL rowversion or native
raw-storage parity is claimed. No opaque epoch, signature or manifest is
rewritten to produce the transfer. No auth/licensing/user/tenant tables are
included. The sole retained copy is removed with identity/hash and process
checks immediately when the corresponding consumer finishes; no transfer
file is committed to Git.

## Commands and offline proof

```powershell
python -B tools/test-own-pg-extension-bundle.py
# After the root seal and live authorization, first dry-run:
python -B tools/own-pg-extension-bundle.py --binary '<sealed ibcmd-rs.exe>' `
  --binary-sha256 '<64 hex>' --commit '<40 hex>' `
  --profile 8.3.27.2214 --profile 8.5.1.1529
# Then one profile per invocation, adding --execute --confirm-owned-targets
# and (only for the approved narrow handoff) --retain-cross-backend-graph.
```

Offline tests were added first; the initial run refused the not-yet-existing
runner. Eight tests pass after implementation: exact complete/empty/missing/
extra/case-swapped child census, cross-bound and corrupt later child,
unchanged root/child identity, exact refusal, frozen unshared CAS selection,
sealed helper hashes, and cross-backend projection's exact two-relation
local-only scope. The inherited named-export and property-update tests also
pass (18 + 12). No Cargo, database, native, or heavy scratch operation was
used in this source-only preparation. Live evidence stays pending until a
new sealed candidate and explicit coordinated execution.
