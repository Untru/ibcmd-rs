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
and show target-Role-free, populated and default-Role variations, but none is an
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
| Add empty Role | Empty-role control (retains scaffold Role) | root member and new descriptor, no Rights sidecar | 2 |
| Add Role with rights | Empty-role control | root member, new descriptor and Rights body | 3 |
| Remove nondefault Role | Rights-role control | remove root member, descriptor and body | 3 |
| Rename existing Role | Rights-role control | root member/name and descriptor/body paths, same UUID and actual body | 5 |
| Remove default Role | Default-role control | remove Role/member/body and bound DefaultRoles reference | 3 |
| Clear default selection | Default-role control | remove only DefaultRoles reference, keep Role and Rights | 1 |
| Assign default selection | Rights-role control | add only the DefaultRoles reference | 1 |
| Rename default Role | Default-role control | root member, DefaultRoles reference and name/path rename, same UUID/body | 5 |
| Remove optional Rights body | Rights-role control | remove only Rights.xml, retain declared Role | 1 |
| Remove last Role | Target-Role-free control, one scaffold Role | remove scaffold root member and descriptor | 2 |
| Remove all roles including default | Default-Role control, both roles | remove both root members/descriptors and target body/default reference | 4 |
| Add first empty Role | Independent truly role-free control | root member and new descriptor | 2 |
| Add first populated Role | Independent truly role-free control | root member, descriptor and Rights | 3 |
| Add first default populated Role | Independent truly role-free control | root member, descriptor and Rights plus DefaultRoles in root | 3 |
| Add Rights to a retained empty Role | Target-Role-free control, scaffold Role with no physical body | add only its Rights.xml | 1 |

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

The extended nine-case plan on each profile (18 cases in total) was
independently exercised with exact frozen manifest/snapshot/source hashes;
all planned path sets and actual materialized source-copy hashes agreed.
New controlled path counts are 1/1/5/1. All source copies were created in
disposable test scratch and removed on exit. No native command or lab
write was performed. The existing empty-to-populated Rights-body transition
can additionally use the future successful add-empty native postimage as
its own frozen before state; it is not assumed from the first-publication
target-Role-free control. The later [first/last Role audit](role-registry-first-last-20261203.md)
establishes that this initial control has one other declared Role and an
absent physical Rights body for it. The final 15-case plan on each profile
(30 in total) covers real role-free before states, last-class removal and
addition of an optional body to this retained empty Role without needing
an unmeasured intermediate before state.

## Current own File structural blockers

The public candidate debug binary built at `394cfbd62` (no embedded
commit; SHA-256
`b8e2c305fe2036d549b209fe62ba8425638a556ba3f2fbe2328457bec9a05974`)
was exercised on eight disposable File cases, all with empty PATH and
both exact runtime profiles. Each valid XML stage prepared successfully;
all eight subsequent exclusive applies refused and the staged 1CD hash
was unchanged:

| Existing edit | Shared blocker on both profiles |
| --- | --- |
| Clear only default role | `configuration-outside-s1: Configuration: Properties/DefaultRoles/Item: removed` |
| Remove the default Role and reference | Same default-role property blocker |
| Rename an existing Role | `the conservative gate refuses descriptors, the restructuring check names no change in them` |
| Add a populated Role | `body-row-unreadable: changed existing Role has no active Rights body` |

The last error is a source/classifier defect, not an invalid new Rights
body: the old declared membership and the effective graph must distinguish
new owners from retained ones before validating their body. Structural
publication must still wait for the measured registry/security transition;
correcting the copy-body check alone is not permission to apply additions.

The test-only `30531d87b` reproduced precisely this last `BodyRowUnreadable`
failure in the portable planner with a role-free active generation and a
new populated Role. The corrected validator checks the complete old graph
and physical owner absence before validating the complete effective Rights
body; a declared existing owner still requires its active body. In the
positive cohort the Role is classified `Added`, and the body is counted
without a framing error. An invalid target stays refused.

Re-runs: `cargo test --locked -p ibcmd-config-apply --test first_publication role`
2/2; `cargo test --locked -p ibcmd-config-apply --lib role_tests` 3/3 including
SQL new-owner absence census, retained SQL guard and ordinary Rights
publication; Clippy on config-apply/restructure-engine all targets passed.
Physical-adapter policy passed with no further baseline changes. No SQL
selected publication rule was broadened. The native structural registry
and assigned-user transition are not yet established.

Actual own File recheck at `bced54c57` (debug binary SHA-256
`e0c744ad7f11a2cfe31444887f3ad39f0b143acada1bb1253d473cd937b7ab3e`):
both new populated-Role stages now progress past body framing and refuse
the independent shared S1 descriptor transition (`the conservative gate
refuses descriptors, the restructuring check names no change in them`).
Both refused applies leave the staged 1CD byte-identical. This confirms
the classifier correction without bypassing structural publication.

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
