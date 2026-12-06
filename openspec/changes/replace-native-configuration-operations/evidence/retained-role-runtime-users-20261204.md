# Compact assigned-user File controls and populated index preservation (2026-12-04)

This is a data-preservation and source-header checkpoint, not general
assigned-user Role lifecycle admission. No user record or credential is
written by the product or committed to this repository.

## Successful independent runtime provisioning

The previous documented COM connection refusal was left unchanged. A new,
separate disposable clean-room File fixture was generated from the public
minimal scaffold, Catalog and common module, with two ordinary synthetic
roles. The initial operator role explicitly included conventional runtime
window and administration permissions. The ordinary viewer role did not
include administration. Both sources were created, strictly imported,
and applied by clean sealed `6a180047465f4` (SHA256
`4165102e4e99f3c9712f6f9a73bda5c8d6d0403865ceedd8a9e72afbc39a322a`),
with platform-discovery variables removed and empty PATH.

Only after own apply completed, the exact installed 1C `ENTERPRISE`
runtime exercised the documented `ПользователиИнформационнойБазы`
application API to create two synthetic users in the fresh owned database,
then confirmed each distinct role and the absence of the other role via
`Роли.Содержит`. Passwords were generated inside the runtime, never logged
or committed. No native source import/export, config apply, admin bypass,
or change to a pre-existing application/database was performed. The exact
runtime receipts are `AssignedRoleProbeOK`; the supported administration API
is documented in the [8.3.27 administrator guide](https://1c-dn.com/library/tutorials/1c_enterprise_administrator_guide_file_mode_8_3_27/).
The actual 8.5.1 runtime, not a differently registered COM build, verifies
its own result.

| Exact runtime | Source files / bytes | File bytes | Immutable File SHA256 |
| --- | ---: | ---: | --- |
| 8.3.27.2214 | 12 / 30122 | 3899392 | `97995973ac5d39daa5101f4d2704a0af9f9b6e478cb274c98f96a9c00dbf133c` |
| 8.5.1.1529 | 12 / 31237 | 3899392 | `e56f4bff7c6e9baa75e1ae4ed8d98efba23f0d9112961f1c246ee40c31a35373` |

The local laboratory receipts are `role-runtime-oracle-20261204-v2/<profile>/base-v4`
and `runtime-v4-out.log` (both log SHA256
`91d6ca077fb2171bd435159c134917ecbf3290ac8c309bebbb754a1250fde606`).
The physical File user relation has three rows, including the two users
whose intended roles were confirmed by the public runtime API. No assertion
is made about the identity or authorization attributes of the other row.

## Read-only physical compatibility and regression

The privacy-preserving `laboratory_preserved_data` example initially
refused verification of the real populated File indexes: the generic
nullable key codec admitted only the previously measured numeric message
component. A temporary, read-only observer compared entire stored index
keys in memory against synthesized generic candidate layouts, never printing
raw keys or any user cell. Both profiles matched **24/24** complete keys
only with the measured nullable collated variable-text layout and ordinary
nonnull boolean presence marker. NULL boolean was not witnessed and remains
refused. The observer was removed; the permanent tests use synthetic
generic table fields, not actual user records.

The new variable-text regression first failed with `nullable index encoding
needs native evidence`, then both new nullable tests and all 44 File crate
library tests passed. Independent read-only verification on each immutable
runtime fixture now checks all 71 nonservice physical table definitions,
7 rows and 29 complete index entries. The four user-security relations
were present; no raw identifiers, row values or hashes of individual
credentials were emitted. The input SHA256 stayed unchanged.

## Corrected canonical control and actual forward/inverse proof

The initial attempted XML edit inadvertently added a terminal CRLF to a
canonical descriptor that has no terminal newline. Strict import was right
to refuse that byte difference. Once the single Comment edit preserved
the canonical bytes, `6a1800474` successfully imported on both profiles.
No new Role header writer is needed; a speculative header-only change
and its tests have therefore been removed. The genuine regression was at
apply: both old candidates refused `nullable index encoding needs native
evidence`, with the staged file SHA256 unchanged.

The corrected codec verified all populated indexes. The mixed fixture with
an ExchangePlan still refused the separate change-registration composition
requirement without modifying the staged image. A second, independently
provisioned clean-room fixture omitted the ExchangePlan, while keeping the
same synthetic runtime role-assignment scenario. The original 3,604,480-byte
File databases were sealed read-only and each candidate used a separate copy.
The exact clean `9779d7cb278a4` binary (SHA256
`895865e87fbc97d43bf43c6ba4b59986d55c145bac3485af2d618a09f3edd963`)
completed own canonical import/apply/export, repeat, inverse and repeat
with empty PATH and absent platform-discovery variables. The old sealed
candidate imported both exact XML edits but refused at the populated index
before modification. The positive candidate contains the subsequently
removed redundant header change; the integrated candidate must re-run this
control after the correction to establish its own evidence.

| Exact profile | Immutable original File SHA256 | Forward File SHA256 | Inverse File SHA256 |
| --- | --- | --- | --- |
| 8.3.27.2214 | `fcdf849e696203f809ecc3e9e300d6df72884632002b96a6214d079b40570dbe` | `60787dbdb29453f22f9129ec3e7aaae5054fcd25eb8035440c73b6286829dcf2` | `e4700078a29d93ba352ef83d64dc331c050ad7b22006aa6fa774dfb1e3d839bf` |
| 8.5.1.1529 | `c919424bf98cedcfab2865218b26621dc16a3c69f797b40b88531f867421415f` | `f78aebca3eae14d126abd34bd47d0ad95a2127bc5cc10826da6efcc939a33d1e` | `ec627998acc158803dcb39ed59b9eebf4306372bae8d05e4f699b7adf9c18e6f` |

For both directions and profiles: all 10 canonical source files matched
exactly, including the unchanged Rights bodies. The separate ConfigDumpInfo
census retained all 10 names and identities, with only the edited Role's
generation changing (including the inverse as a new generation). All 67
nonservice physical relation definitions, 6 rows and 25 index entries
were verified unchanged, including the four user-security relations and
three user-table rows. Both repeated apply commands were byte-identical
to their preceding image; the original SHA256 was unchanged. Receipts
are under `role-runtime-isolated-20261204/<profile>/canonical-role-comment-control`.

This proves a descriptive edit, not assigned-user membership, default-role,
or administration-changing transitions. The SQL assigned-user preservation
and mixed distributed-registration composition remain separate open tasks.

## Integrated clean candidate replay

The clean integrated `858749f322ed0f61a247ff5e579790f807acc750`
candidate (SHA256 `e901be4ef1bba67c1d56038744a5bc35bc36c6981737984e33672774f566b5d8`)
contains no redundant Role header change. It completed all eight directed
own File runs on the original isolated and distributed fixtures, both exact
profiles, with zero native invocations. All ConfigDumpInfo names and
identities remained exact; only the edited Role's generation changed.
Every repeat was byte-identical, all original File hashes were unchanged,
and both Rights bodies and all nonservice rows/index entries were retained.
See the [integrated distributed display receipt](distributed-descriptor-display-20261204.md).
Assigned-user structural and Rights-changing publication and actual SQL
assigned-user preservation remain open.

## Exact current assigned-user File replay with immediate cleanup

The clean integrated `541148c9fcd47fd4f8596ed2cfcc77a8ea89774c`
candidate (SHA-256 `3fb53440cfb65f645af9882b37118e398b041829fcae6da8e51fdc74cb030839`)
and freshly built counts-only `laboratory_preserved_data` comparator
(SHA-256 `4a681297628bd66a1783d16a17be2ed36d72aeca7cace91678ea5079cd27cfed`)
replayed the four exact original isolated/distributed File controls through
`tools/own-retained-role-display-file.py`. The command validates the
candidate and comparator digests, profile, frozen File hashes and reserve;
its default is read-only preflight. The active/source database operations
use only ibcmd-rs with empty PATH and no platform-discovery variables.

```text
python -B tools/own-retained-role-display-file.py --binary <sealed-candidate> --binary-sha256 <sha> --commit <commit> --compare <sealed-counts-only-comparator> --compare-sha256 <sha> --execute --confirm-owned-targets
```

All **8/8** directed actual runs passed. Each profile's isolated control had
10 canonical files/ConfigDumpInfo identities, 67 nonservice tables, 6 rows
and 25 verified index entries; its distributed control had 12 identities,
71 tables, 7 rows and 29 index entries. All four complete user-security
relations and three user-table rows remained unchanged. The comparator
emits aggregate counts only (no user/authentication values, hashes of
individual user records or credential material). Only `Role.ProbeViewer`
generation changed in ConfigDumpInfo, all four reverse/repeat pairs were
exact, and all immutable originals were unchanged. No rights body or user
assignment was edited.

All four uniquely owned scratch directories were removed immediately after
their cases, including the disposable databases and exported source trees
(30,486,348 bytes inventoried). Compact per-file hashes, metadata identity
proofs, commands, redacted count logs and the run manifest were retained.
Run receipt SHA-256:
`aadbff296fbdb4e6b88ee0c8f7ab51899f171d6214f6c4e9aeec70028092c33f`.
The comparator and candidate are retained as small sealed executables,
independent of the disposable build cache. The offline receipt parser tests
also verify refusal when an unrelated generation changes. This is still
descriptive assigned-user File publication, not evidence of assigned-user
Role membership/Rights/administration transitions or their SQL equivalents.

## Assigned-user SQL replay: descriptive edit, failing-first

Candidate `0c31949d2713007bd6be308d8a5f9ae9f08c51b6`, executable
SHA256 `097201d493a6dcd025d180236df8148d5689d0ac56465b14599a8e47f2654d5b`.
`tools/own-retained-role-display-sql.py` starts from a disposable copy of the
same immutable public File seed. All source creation, export, import and
apply operations are performed by the sealed candidate; the exact installed
Enterprise runtime is exclusively used for synthetic user provisioning via
its application API, not source I/O. A one-time administrator password is
used only within the test for ordinary authenticated removal of the test
registration and is not stored in receipts or source.

On MSSQL 8.5.1.1529 isolated, the runtime confirmed user provisioning and
role assignments, then ordinary authenticated unregister succeeded.
The held census had 73 relations and three user rows; the other three
user-security relations had zero rows. The forward comment-only source
stage succeeded, while apply refused `staged descriptor has no typed
Catalog/Document Help route`. Every relation, including all user data, and
the entire staged preimage compared equal before/after refusal. The
comparison is an in-memory salted aggregate per relation: no individual
user values, authentication material, or security hashes are emitted.
The target was dropped with verified absence and scratch was removed
(3,922,883 inventoried bytes); no native source invocation.
Run `own-assigned-role-sql-2d107e96409a42a9ab88ea108c6f3c71`, manifest SHA256
`a354eb14e6769ecc0782f187ea51b190b69e6713f1ae2bdd3ac94ab5ca51c520`.

Earlier registration attempts on 8.3.27 MSSQL and PostgreSQL, and 8.5.1
PostgreSQL, refused; their owned candidates were dropped. One earlier
8.5.1 MSSQL test registration remains because the runtime requires
infobase-administrator authentication to unregister it. The owned SQL
data/log allocation totals 64 MiB; the independent source and temporary
copies total under 4 MiB. Exact custody and a source hash inventory were
saved; a subsequent filesystem cleanup request was blocked by tool policy.
No protected registration or database file was removed, and no further
assigned-user SQL replay may accumulate similar scratch until resolved.
The new runner separately prunes verified idle source-only scratch when
registration cleanup refuses, and stops its matrix before the next case
if cleanup cannot be confirmed. The same inter-case gate is applied to
the root resource and registry SQL runners.

The isolated SQL descriptor proof now reuses the existing exact retained
display/Registry binding, independently verifies the unchanged Node owner
namespace, and transactionally guards both the registration-table absence
and extension preimage. Only descriptor display changes qualify; rights
body or membership changes are not admitted by that proof. Distributed
scope still uses its existing explicit registration transition. The test
`isolated_role_description_preserves_rights_without_security_lifecycle`
failed before the correction (no publication proof), then passed on both
profiles without changing the Rights body or Registry bytes. This is a
unit result, not successful live assigned-user SQL acceptance. The live
matrix, including actual Roles/Rights/membership and nonempty security
relations, remains open.

## Assigned Rights body and fresh runtime permission controls

Using the same clean `3be9c8135` candidate from the completed resource
matrix, SHA256 `14fbbcaea5e4572f26ae5c6a8a7c088d6e6b46c485fc700e09da2ed9ac8fe4e6`,
the File driver `--edit-kind rights-revoke` changes only the synthetic
viewer Catalog's Read and View grants to explicit false values. All four
immutable assigned-user File controls (isolated/distributed, both exact
profiles) imported the staged body, then refused apply with
`Role lifecycle requires the separate assigned-user security transition`.
Every stage and frozen original stayed byte-identical on refusal. All
four disposable trees were removed (30,250,770 inventoried bytes).
Run `own-role-display-clean-672312add2b2400db9dadadcba11cb2c`,
manifest SHA256 `787966f5066f6a42fc6e113076065aa88e669f245908b536dc6198e70181ebc1`.
This is a genuine retained assigned-user failure, not an authorization
transition proof. The separate guard is not removed to make the test pass.

`tools/own-role-runtime-permissions-file.py` generates a fresh own-only
File configuration for each initial grant/revocation condition. It uses
only the exact Enterprise application runtime's ordinary user provisioning
API and authenticated synthetic viewer sessions to independently observe
the actual effective Read/View decision (`ПравоДоступа`, with a role
membership check), not a comparison of purported permissions inside SQL.
See the platform's [access-rights verification guidance](https://its.1c.ru/db/content/v8std/src/700/i8100737.htm).
No native source operation, pre-existing user login or user/security row
extraction is performed. The disposable password remains in process memory.

Both initial granted conditions provisioned the synthetic users and the
normally authenticated viewer reported `RoleProbeRightsAllowed`, using
the exact 8.3.27.2214 and 8.5.1.1529 runtimes. Both initial revoked
conditions failed at the own XML import, before runtime provisioning:
`Role rights writer: the written row reads back into a different Rights.xml`.
This isolates a separate base-free source writer/readback defect even in
the absence of any users. All four fresh disposable File trees were
removed. Run `own-role-runtime-permissions-8fbc82de4c4840d99b61b20177b7b61a`,
manifest SHA256 `c1611a46186afdcb6d6e01449bf276a35ba5c2324b8dc27e79996c8de6963fae`.

The root regression
`base_free_role_readback_accepts_only_measured_equal_default_projection`
first failed with the same readback error. The writer had already stored
the authored false values correctly. It was the internal readback check
that compared them to the native exporter's presentation (which omits
unrestricted top-level rights equal to `setForNewObjects`, then omits an
empty object). An independently measured presentation rule already existed
in `role_source_matches_export`; the internal row-readback now shares
that exact typed projection. New default projection is allowed only in
the measured complete native XML envelope with bound metadata and right
identities. No stored right is removed, reordered or changed, and the
assigned-user security gate is unchanged. Both dialects test both default
values and non-default values; unknown metadata, rights and XML envelope
attributes still refuse. The regression checks the actual compiled plain
row is identical to the typed writer's row.

Verification: three root role-writer tests passed, 239 metadata-blob tests
passed, the config-check target/parser refusal test passed, and all four
`cargo xtask check --base a1d35c3dd8a14e632507f93e08284e258dbb96f4` steps
passed. Strict OpenSpec and physical-adapter policy passed. The offline
cleanup and check/Role receipt test suite ran 17 tests (16 passed, one
platform-specific skip). The existing integration test
`file_infobase::own_file_role_rights_change_preserves_native_dependency_and_unrelated_state`
also passed (1 test, no failures). The fresh sealed runtime permission matrix is
still required to prove the initially revoked case's actual application
behavior; passing a compiler test is not a runtime or assigned-user
transition acceptance claim.

### Sealed positive initial Rights controls, all three backends

Fresh own executable `85693825438881e816df18f7195819c69b8eb357`
(`dirty: false`, SHA256
`5953153e21d1228d59d77038af5ef5e72b7a15241d10a2a1af12dfd1e470ceba`).
Both previously refused initial revoked sources now import, apply and
export exactly the independently predicted canonical source (the single
default-false Catalog block is omitted; every unrelated file is exact).
The initially granted sources also remain exact. Four fresh File controls
then use the normal application API and an authenticated ordinary reader
session with the distinct synthetic test role, confirmed by role
membership and the documented access-rights function:

| Exact File runtime | Initial granted Read/View | Initial revoked Read/View | Exact source |
| --- | --- | --- | --- |
| 8.3.27.2214 | allowed | denied | 2/2 |
| 8.5.1.1529 | allowed | denied | 2/2 |

Each permission result comes from the actual Enterprise runtime, not an
inferred metadata value. Only own candidate performs source/configuration
operations. Four disposition checks and four permission observations pass.
All four disposable File databases and temporary sources were removed,
including the synthetic account data; the immutable seed hashes were
unchanged. No account secret is in the receipt. Run
`own-role-runtime-permissions-dbf70b0367ca4174ba3ebbc38877f2a5`, manifest
SHA256 `99f7b1bea6526a2d7b54828780dfd03a44b0d0e908cddf34e4377aa70d136998`.

The independent `tools/own-initial-role-default-rights-sql.py` runs the
same explicit-default source on both SQL backends and both exact profiles.
All four initial create/import/apply/export/repeat cases pass the exact
canonical Rights and unrelated source comparison, ten ConfigDumpInfo
identities and the complete unchanged database on no-stage repeat. All
four security relation counts are zero: no synthetic SQL user is
provisioned, no application registration or platform operation occurs.
All SQL targets are dropped with verified absence. Run
`own-initial-role-default-rights-sql-1396dfb7645345e6957a292acad3ef8f`,
manifest SHA256 `d3bcd342cfb92b530420739a0d74860ec2599a3e5c107bcf1f22a6a90b7e2f38`.

Combined final scratch cleanup: four File and four SQL cases,
62,638,714 bytes of inventoried scratch; build cleanup 21.9 GiB debug and
3.7 GiB iter, retaining only the 79,066,112-byte sealed candidate and
compact evidence. This independently proves the source writer and initial
runtime behavior without users at publication time. It does not yet
prove a retained assigned-user Rights update or role membership/default
changes; the separate security transition and its acceptance stay open.
