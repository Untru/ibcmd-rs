# Existing Role lifecycle publication (intermediate scope, 2026-12-04)

The existing-role source intake and complete registry projection were
already implemented, but the actual apply still refused Role membership,
optional Rights insertion/removal and DefaultRoles updates. The permanent
File integration test
`file_infobase::default_role_source_stage_clears_the_pair_and_removes_the_bound_role`
was extended to perform real apply and reverse apply. It was red before
this admission with `shared S1 admission refused ... S1:
configuration-outside-s1: Configuration: Properties/DefaultRoles/Item:
removed (a property no rule covers)`. On implementation it passed on
8.3.27.2214 and 8.5.1.1529: the exact Role and Rights logical identities
were removed, the default pair was cleared, the exact projected registry
was installed, and the original registry and Rights payload were restored
on reversing the stage. Application rows remained unchanged.

## Complete source and physical binding

The shared planner binds only the specific checked Role graph delta:
membership, descriptor identity/name, optional Rights state, and ordered
default-reference changes. It verifies the complete old and new descriptor
and Rights graph, exact versions/deletion census, the Configuration shell,
and any co-published registry-only leaf. It cannot consume an unrelated
root, runtime or data-schema change.

For this intermediate no-assigned-user transition, the storage adapters
require the actual four user-security relation identities, ordered columns
and zero row counts under their publication locks. The identities match
the frozen native File controls and the SQL Server/PostgreSQL creation DDL
in `docs/apply/evidence/native-create-8.3.27/`. Missing/unread/nonempty
relations are not proof of absence. File and PostgreSQL derive facts from
their locked physical census; SQL Server revalidates its complete Config
snapshot and locks/rechecks the security relations in the publication
transaction. There is no direct user-security row mutation.

The SQL Server ordinary route supplies only exact proved role-owner and
Rights row identities to its gate; the selected retained-only Rights reader
is superseded only for that fully bound route. Its removal census now
separately counts all physical parts and distinct logical row names.
The default-role checker exception is the named typed property of the
specific root, not a general exception for Configuration changes.

## Checks

- `cargo test --locked -p ibcmd-config-apply --lib
  role_lifecycle_binds_sql_and_shared_plan_without_security_data_writes
  --no-default-features`: 1 passed, exercising 8 directed transitions per
  profile (first Role and Rights addition, complete removal, optional body
  addition/removal, default-only set/clear and joint first/last default
  membership). The SQL Server bound plan and shared PostgreSQL plan
  agree on each projected registry. Missing or occupied security census
  is rejected in each case; schema is unchanged.
- `cargo test --locked -p ibcmd-config-apply --no-default-features`:
  all 361 unit tests and enabled integration tests passed; the existing
  explicitly owned native/live SQL cases remained opt-in.
- A separate exact multipart Rights gate regression passed: a missing,
  different-name or different-kind projection cannot admit the body.
- `cargo clippy --locked -p ibcmd-config-apply -p ibcmd-metadata-model
  --all-targets -- -D warnings`: passed.
- Physical-adapter policy guard passed with its unchanged baseline;
  strict OpenSpec validation passed.
- The complete local `cargo xtask check --keep-going` on the Role
  implementation checkpoint `e30677b22` completed all 36 steps.
- The immutable Role controls (30 isolated authored transitions, both
  exact profiles) were checked by the replay driver in read-only mode.

## Compact actual File replay

The `iter` build of `e30677b226b09a716bb26dff37097ecad1e19ac7`
reported `dirty=false`, executable SHA-256
`ca6af1743297b6d34b8e2aef6e7260e635b51181548b941c38e60b2e8cd4c8c3`.
The independent reader SHA-256 was
`9898015f135f74bbd7d3117671d92d80a84bcc8f95aa1528f38da26360ead123`.
The Windows replay uses a single disposable compact database at a time,
with empty PATH and no native process, validating the original controls
before and after. It overlays the exact authored Role changes onto the
own canonical baseline tree and checks the canonical metadata structure,
Rights and default references; every unchanged non-Role source path
must stay byte-exact. It also checks all retained physical data and schema,
empty staging, forward/reverse export, complete restored inflated registry
and idempotent repeated apply.

The first corrected-format run (receipt
`own-roles-registry-matrix-450da87fa0e24099a3ea2ddddc783f9d/manifest.json`,
SHA-256 `cfa14db064fb08067860966124d83cd5555c15b959ef7a45f6216c7d85199fb8`)
ran 312 commands. Twenty-four valid existing-stage cases (12 per
profile) passed all logical checks and the exact reverse XML/data/schema
and inflated registry checks; eight also had byte-identical compressed
registry, sixteen differed only in its compression. The six historical
first-Role preimages are not valid ordinary database versions maps:
the 27 header says 55 for 55 nonempty pairs plus generation, and the 85
header says 73 for 73 plus generation. This is the previously recorded
malformed `roles-all` control, not a second accepted database dialect.
All six imports succeeded but apply refused and kept the staged image
unchanged, as it must under the existing count guard.

The six first-Role cases were independently repeated on **valid**
role-free images. On each isolated frozen, valid empty-role control, own
remove-last-role first created the role-free preimage. The replay then
used the same Role descriptor/Rights donor to test first empty, first
Rights and first default Role (both profiles). All 96 commands passed,
including exact compressed and inflated reverse registry. Receipt
`own-roles-from-valid-registry-matrix-d9c48ee7aa274b63ac37dad0afc2551d/manifest.json`,
SHA-256 `9d99e7fea7402bfff34a0d53eb6135c3b722627bab2b0f46be22b59470e9f041`.
Thus all 30 intended Role cases have an actual valid own File roundtrip
(14 exact compressed, 30 exact inflated); six additional malformed
preimages were correctly refused. These are own roundtrips from measured
native first-state controls or valid role-free images derived from them,
not same-stage native export comparisons. The malformed-count guard and
native-source parity baselines have not been relaxed.

## Same-stage File and SQL oracle lanes

The shared canonical Role overlay is now used by
`tools/native-role-lifecycle.py --matrix roles` and
`tools/native-retained-registry-sql.py --matrix roles --controls <controls>`.
Both derive the actual native role-free preimage by removing the last
Role from a valid empty-role seed; they do not treat a malformed historical
version counter as valid. The six own derived-first cases still pass
after extracting the shared helper (96 commands, repeat receipt
`261eed0631228ec731f59b9a46aa33b648651fcc0439c1ba49649ca21abc12f5`).

The File driver accepts a sealed `--candidate` and `--candidate-sha256`,
copies each newly captured native staged image byte-exactly, and runs
the candidate with empty PATH. It records every native/candidate export
path (including ConfigDumpInfo), table definition, nonservice data,
raw service row, inflated registry, repeat, and reversed source. SQL
replays clone an actual native stage within the independently bound
disposable SQL cluster and additionally record the inflated registry
and semantic Role-source differences. No SQL capability or equality
gate is weakened by those extra diagnostics.

Dry-run verified the 30 File cases and the 60 SQL cases (two backend
types), both exact platform executables, the immutable controls and
the candidate hash. The comparator self-check on a frozen generated
File snapshot found no differences and the SQL bytea decoder reproduced
the identical inflated registry. These are orchestration checks, not
live parity results. With the unchanged reserves, estimated File peak
including the candidate clones is 4,236,158,510 bytes above 15 GiB,
and full SQL peak 4,194,304,000 bytes above 20 GiB. At preflight only
16,158,228,480 bytes were free on the laboratory volume, so both lanes
correctly reported ineligible and wrote no native/database artifacts.

This is a real intermediate step, not complete #817 acceptance. Native
same-stage publication and live PostgreSQL/MSSQL execution, the independent
assigned-user deletion/rename/default/security transition, mixed runtime
families, and full source/CF/EDT lifecycle evidence remain open. The
MSSQL exact-build capability gates are unchanged; a synthetic planner test
does not certify an unmeasured SQL backend profile.

## Own SQL matrix completed (2026-12-04)

On the same two exact profiles, the clean sealed `baf5456f424b` candidate
(SHA256 `76c46c8c8c02a56c3a4a8972bedc8b3a8016c9c1a99982f01d78a1252eec0b62`)
completed `tools/own-retained-registry-sql.py --matrix roles` on separately
owned disposable MSSQL and PostgreSQL databases. The independent custody
checks and all 974 recorded steps passed. No native invocation occurred.

| No-assigned-user transition | MSSQL 27 | MSSQL 85 | PostgreSQL 27 | PostgreSQL 85 |
| --- | --- | --- | --- | --- |
| Retained Role rename with Rights | PASS | PASS | PASS | PASS |
| Remove last Role | PASS | PASS | PASS | PASS |
| Add first Role with Rights | PASS | PASS | PASS | PASS |
| Retained Rights edit | PASS | PASS | PASS | PASS |

All 16 individual receipts report empty forward/reverse staging,
exact reverse XML, DBNames and inflated registry. Both directions and
repeat were checked against the source-bound stages. All 16 owned
candidates were dropped after custody verification and absence confirmed.
Aggregate receipt `own-retained-registry-sql-f511980e5d7a40c190c51e5cd9a509fe/manifest.json`,
SHA256 `f2f0c9d2590a78fef6a9ae6415926d94f1756f7c96ed455eb0fea62ae23c40d2`.
This is live own-only SQL evidence for the four specified cases, not
same-stage native parity or assigned-user structural transition proof.

## Expanded retained Role body matrix (2026-12-04)

The clean sealed `0c8b470d5625b362b4c8a9dba25940da4d14edfd`
candidate (SHA256 `edf34855a1e85dd7c1821dbb48504d80817ca5d3133b0bf3772b4273580f877a`)
ran the following additional no-assigned-user transitions:

| Transition (forward, repeat, inverse) | MSSQL 27 | MSSQL 85 | PostgreSQL 27 | PostgreSQL 85 |
| --- | --- | --- | --- | --- |
| Add empty / Rights Role | PASS (2) | PASS (2) | PASS (2) | PASS (2) |
| Remove Rights / default Role | PASS (2) | PASS (2) | PASS (2) | PASS (2) |
| Clear / set / rename default | PASS (3) | PASS (3) | PASS (3) | PASS (3) |
| Remove all Roles | PASS | PASS | PASS | PASS |
| Add first empty / default Role | PASS (2) | PASS (2) | PASS (2) | PASS (2) |
| Remove Rights body, keep owner | Import refused | Import refused | PASS | PASS |
| Add body to retained Role | Inverse import refused | Inverse import refused | PASS | PASS |

All 48 cases finished, 44 passed; all 48 owned databases were dropped,
their absence verified and their case scratch cleaned (398,306,212 bytes).
No native invocation occurred. Aggregate receipt
`own-retained-registry-sql-f97e920e7eb44d268175ed62c9165220/manifest.json`,
SHA256 `cb866f05650aac813466c6f8a1a41ad5e055a87b26ba5a19f32dddd299714cc9`.

The four refusals isolate the same MSSQL source-intent gap: a missing
`Rights.xml` of an existing Role was not represented as a typed body
removal, even though its unchanged descriptor remained in the tree.
The import guard refused before writing ConfigSave. The regression
`mssql::delta_stage::tests::missing_retained_role_rights_requires_actual_prior_descriptor`
failed first (empty removal set instead of the exact retained Role row).
The source-bound omission planner now requires the prior descriptor and
body version, exact descriptor identity, unique row and supported typed
source route; whole-object removal and unproved omission remain refusals.
Targeted regression results: two delta-stage tests, three stage-guard
tests and one override-stage removal test passed. The four live MSSQL
failures still require replay on the corrected sealed build.

### Corrected MSSQL replay

The clean `cb4a2840682b11cd8f162beb7fe5c810ecc8d9ab` iter candidate
(SHA256 `091569bd92bc7f432c312fc29ec2d89e222165f0e4897fc4bd2a4d381a4a0e38`)
ran precisely the four previously refused cases: both directions of
retained optional Rights removal/addition on both exact MSSQL profiles.
**4/4 passed**, with exact staged/source readback, application, repeat,
inverse source and inflated registry, and no native invocation.
All four disposable databases were dropped and verified absent; their
31,397,468 bytes of case scratch were removed.
Receipt `own-retained-registry-sql-df093bef1783408e9c9fcbd6869f8773/manifest.json`,
SHA256 `f133a43694083b14358b0f7080d8634e21f5f347d5858401ea09e497c1c0eecc`.
This resolves all four failures from the expanded 48-case cohort: along
with the prior 16/16 cases, every one of these 64 no-assigned-user SQL
scenarios has passed across the exact sealed checkpoints. It is not a
single-build complete Role or assigned-user structural acceptance claim.
