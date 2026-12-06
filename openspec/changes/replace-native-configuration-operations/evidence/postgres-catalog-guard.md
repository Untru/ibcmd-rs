# PostgreSQL catalog mutation guard

This follows the persistent type-identity correction. A complete public-table
lock did not protect an automatic array name from concurrent supported type
DDL. A serializable transaction could keep reading its old catalog snapshot
and successfully DROP the table. The retained rollback-only probe establishes
that extra source rechecks inside that old snapshot cannot close this race.

## Protected snapshot and credentials

Any application table/type CREATE, DROP, rebuild or rename, including first
publication with physical tables, now uses two transactions. The first only
builds an immutable source-bound plan and reads its complete physical facts;
it writes no recovery artifact, seal, DDL or service state and rolls back.
The second takes the sorted complete public ACCESS EXCLUSIVE lockset, followed
by SHARE locks on persistent definition catalogs, before its first snapshot
SELECT. It rereads the entire source, inventory and physical context and binds
them and the full replaced-table facts to the preview. A source or physical
change refuses before any write. The owned pure plan is reused only after
these exact bindings pass; no old database snapshot survives the rollback.

The protected per-database catalogs are `pg_attrdef`, `pg_attribute`,
`pg_class`, `pg_constraint`, `pg_depend`, `pg_description`, `pg_index`,
`pg_inherits`, `pg_namespace`, `pg_policy`, `pg_publication_rel`,
`pg_rewrite`, `pg_seclabel`, `pg_statistic_ext`, `pg_trigger` and `pg_type`.
These are the mutable persistent dependencies of the captured physical
definitions. `pg_statistic_ext` holds CREATE STATISTICS definitions; derived
ANALYZE payloads are not additional lock targets.

PostgreSQL's [LOCK privileges and snapshot ordering](https://www.postgresql.org/docs/18/sql-lock.html#SQL-LOCK-NOTES)
apply. The caller must already possess the privileges for these lock modes;
an ordinary table owner can lack them. Missing permission produces an explicit
error before artifacts or database mutations. Conflicting locks use NOWAIT
and propagate the server error. There is no GRANT, role/membership change or
unsafe opt-out. Module-only publication, no-op and first publication without
physical DDL retain their former lock requirement. Recovery takes the same
strong guard whenever it must DROP/recreate tables, including first recovery;
non-destructive recovery retains the former requirement.

Planned final/generation and witness row/array type names are reserved against
the actual protected namespace. Native identifier casts determine array-name
clipping; no guessed clipping or parameter-count cap is used. Existing names
are allowed only when their OIDs belong to the exact replaced table. The
reservation rejects displacement of an unrelated automatic array before
CREATE. Raw row/array names and namespaces also remain in preserved/created
physical postimages. Older unreleased packs without these facts cannot prove
an exact destructive restoration and fail closed.

## Real SQL evidence

The red test held the prior full public-table lock. Concurrent CREATE TYPE
collision still succeeded, so the new test failed with `concurrent array
displacement succeeded while apply holds protected catalogs`.

On fresh owned clones of both retained synthetic profiles, rollback-only
controls first proved that each of these supported SQL operations changes
persistent definitions. Under the new guard each competing operation fails
with PostgreSQL 55P03, rolls back and leaves the full source/catalog facts
unchanged:

| Concurrent operation | Captured definition |
| --- | --- |
| Composite-name collision | Automatic array identity |
| Row/array type COMMENT | Type annotations |
| Constraint COMMENT | Constraint annotations |
| ALTER INDEX RENAME | Index name |
| ALTER SCHEMA RENAME | Namespace name |
| ALTER TYPE SET SCHEMA | Type namespace |
| REVOKE on type/table | ACL |
| ALTER COLUMN SET STATISTICS | Column definition |
| ADD CHECK | Constraint definition |
| CREATE STATISTICS | Statistics definition |
| CREATE POLICY | Row-security policy |
| ALTER PUBLICATION ADD TABLE | Publication membership |

The installed server has no security-label provider: real SECURITY LABEL
returns 22023. A separate pg_seclabel ROW EXCLUSIVE writer-intent conflicts
with the guard, but this is explicitly not a provider-mutation parity claim.

Additional live checks cover four external changes between preview and final
snapshot: staged headers, row-type annotations, array identity and relation
inventory. Each refuses before artifacts and preserves the external change.
Four independent final/generation row/array-name reservations reject unrelated
types without displacing them.

Permission checks transfer only disposable table ownership to the existing
builtin `pg_read_all_data` role and use session SET ROLE. They create no role,
membership or grant. First/structural DDL and destructive first/structural
recovery refuse for missing catalog permission. Module-body and first without
DDL apply, repeat as no-op and recover exactly under that same role. Denied
publication also has byte-identical complete pg_dump before/after output,
with a fixed restriction nonce.

The test catalog comparison retains persistent definitions but excludes only
six documented pg_class maintenance estimates/freeze horizons. A separate
real ANALYZE probe changed those estimates without changing a definition;
the initial raw-catalog comparison had two intermittent assertions while the
complete dumps were equal. The failed receipts remain retained. See the
[pg_class maintenance-field definitions](https://www.postgresql.org/docs/18/catalog-pg-class.html).
The production physical witnesses already select definition fields, not these
maintenance counters.

## Validation boundary

The following records the original checkpoint. The later
[final-binary verification](postgres-catalog-final-verification.md) closes
its successful structural recovery and pre-box/live-binary gaps without
changing production code.

The final live matrix passed all 18 selected cases on the two profiles.
`cargo test --locked -p ibcmd-config-apply --all-targets` passed 271 ordinary
tests; 13 database opt-ins were excluded from that ordinary invocation.
`cargo xtask check --base <type-identity-component>` passed format, workspace
crate clippy, root compilation and the affected package tests. Strict
OpenSpec and the policy guard passed. Policy registration adds only the
reviewed empty catalog-module entry and preserves every earlier record.

The retained live test binary and its complete indexed source patch precede
only the final allocation change that boxes the large preview enum variant.
Final clippy and package checks include that allocation change. No database
semantics changed in it, but the final manifest records the binary/source
distinction rather than assigning the live binary a later source hash.

The four older displaced-source/postimage identity runs were not repeated
under this latest guard after the shared disk reached its low-space stop.
The live recovery cases here prove permission refusal before destructive
writes; they do not replace a successful structural recovery rerun with the
latest guard. This remaining validation must be completed by the independent
review when resources permit. The prior 527-test root integration was not
repeated for this backend-only increment. Forty completed owned SQL clones
were removed after verifying no sessions and retaining their receipts; the
original native references were unchanged.

No native platform, SQL translation, fake SQL provider, proxy or new cache is
used. All candidate processes have an empty PATH. This increment protects
the admitted empty-table structural route; populated restructuring and the
remaining full #817 acceptance are still separate unfinished work.
