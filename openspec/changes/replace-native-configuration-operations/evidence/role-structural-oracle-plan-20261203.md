# Existing Role membership: missing isolated native oracle

## Evidence boundary

The historical restructuring-check native report records `p7a_objects_add`
and `p7b_objects_remove` with a CommonModule, Catalog and Role changed in
each same stage. It confirms the Role is not itself a storage-restructuring
object; the Catalog does change the database schema and its removal also
restructures other registration objects. The retained summaries and
classification matrix do not isolate the Role registry/service or physical
security-state transition. The historical external lab described in the
report was not available for a complete raw before/stage/applied recheck.

The independent initial Role controls on both selected profiles are complete
and show empty, populated and default-Role variations, but none is an
existing-state add, removal, rename or assigned-user transition. The
existing Rights-only witness changes the retained body, not membership.
All six frozen initial snapshots contain zero rows in the three user tables,
user-work-history and the four extension registration/restructure relations.
No inference is made about nonempty user assignments from that fact.

Consequently no new structural Role admission is installed by this step.
The current reusable typed Role-body planner and first-publication registry
builder do not prove how a retained native registry is spliced, reordered,
default references updated or security assignments retired or retained.

## Compact follow-up oracle

`tools/native-role-lifecycle.py` uses the exact frozen independent controls
(manifest SHA-256 `ffe301d03a7b96cc4fae7baf14b7f43cbb329142929a3c5f39b4fd5fa8668b02`)
as read-only inputs. It requires explicit local laboratory and native/reader
binary paths and reader SHA-256. Its default mode validates every source
tree, frozen database/snapshot hash, proposed edit and changed-file set,
without creating a database or running native code. `--execute` is deliberate
opt-in, with one newly owned serial native cache per profile and only F
disposable directories. The lab reserve is 15 GiB for File, and the SQL
follow-up reserve must be at least 20 GiB.

| Native same-stage transition | Start | Only source change | Paths |
| --- | --- | --- | ---: |
| Add empty Role | Empty-role control | root member and new descriptor, no Rights sidecar | 2 |
| Add Role with rights | Empty-role control | root member, new descriptor and Rights body | 3 |
| Remove nondefault Role | Rights-role control | remove root member, descriptor and body | 3 |
| Rename existing Role | Rights-role control | root member/name and descriptor/body paths, same UUID and actual body | 5 |
| Remove default Role | Default-role control | remove Role/member/body and bound DefaultRoles reference | 3 |

Each case is repeated independently on 8.3.27.2214 and 8.5.1.1529. The
native before application, actual ConfigSave stage, applied result and
repeat application are copied and hashed, with complete service rows,
DBSchema/SchemaStorage, physical table definitions/data census, native
before/after source exports and stdout/stderr. The preimage user and
extension-registration emptiness is asserted on each actual copy; absence
or unreadable rows cannot be mistaken for an empty security table. Retain
the source and all outputs even on a refusal. The original frozen controls
are checked unchanged.

The read-only plan ran successfully (ten cases; controlled changed path
counts 2/3/3/5/3 on each profile), log SHA-256
`72B3BE44DE1FA35E49A7553B5E6CD83B2777000AC08503EBE6C0BD5764418BE8`.
No native process was started and no laboratory output was written by the
plan. The database fixtures are approximately 4 MB each.

For the subsequent acceptance, replay each actual frozen native stage on
the candidate without platform executables. Compare exact logical registry,
DBNames, all SI payloads and other unaffected application/security rows;
compare generation/clock values using already measured epoch invariants.
Bind complete stage/active ownership and guard removal against dangling
references before a publication. Extend with matched PostgreSQL/MSSQL
disposable databases only after the File source/stage contract is measured,
with complete physical SQL catalog and security row snapshots. A separate
positive populated-user/default-role cohort must be created through supported
native user administration on disposable bases; do not modify user assignment
tables directly or grant existing-role structural admission from this empty
security cohort. The actual native transitions remain pending under #817.
