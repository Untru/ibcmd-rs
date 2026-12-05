# Task 7 — compact fixture databases and original CFE save, 2026-12-05

## Compact MSSQL infobases from the actual public fixtures

The unchanged fixture pin is `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
The existing `extensions/combined-real-world/input/base` contains eight
XML files per exact profile (35,864/37,006 bytes). On native-free own
create/import/apply/export, the two first comparisons revealed only
canonical cross-family ordering in `Configuration.ChildObjects`. The
independent archived native roots on both profiles prove the stable family
order; the harness requires the exact resulting order and preserves order
inside each family, all other XML, identities, CDI parent and raw version
binding. No product normalization was changed.

The two complete reruns (346 command/custody/census steps) succeeded:
[fixture evidence](own-task7-fixture-mssql-harness-20261205.md).
Every test database and its verified output was removed. The main
configuration is nonempty, but this base fixture has **no installed
extensions or separating declarations**. Its 55-file authored extension
source is not a persisted registry or schema-generation fixture. Do not
count the empty lists/bundles or exact refusals as populated lifecycle proof.

## Exact live local active CFE saves

Sealed product `30ca608ac34a8a59b4bf10f7dc18bbdac3b19394`, dirty=false,
SHA-256 `1f48d3233f05812ea008af598b1449bafa05223ee7b68d5d5b4236588bcdcf60`
(143,974,912 bytes). The public `config save --extension` route writes the
original packed `configinfo` and all addressed content rows through one
guarded Format15 publication, without a new opaque identity or XML compile.
Parent and temporary file identities are checked at reopen/commit/cleanup;
no existing destination is replaced. A post-commit cleanup obstruction is
explicitly distinguished from a refused publication.

| Backend and profile | Positive CFE saves | Expected refusals | Independent element equality |
| --- | ---: | ---: | ---: |
| File 8.3.27.2214 | 1 | 3 | 3/3 |
| File 8.5.1.1529 | 1 | 3 | 3/3 |
| PostgreSQL 8.3.27.2214 | 6 | 3 | 18/18 |
| PostgreSQL 8.5.1.1529 | 6 | 3 | 18/18 |

The File runner derives expected packed/unpacked lengths and hashes
directly from the immutable historical raw CAS images. Explicit 27 and
implicit 85 both succeed. Readback checks every entry, complete index and
Format15/storage-word layout; missing, incompatible dialect and occupied
destinations refuse exactly. Both source files and the sealed binary are
unchanged; neither original base was copied. Manifest SHA-256:
`a7a8ff3eb98859bdad7f4f42857d714bce59a7d44c5447c69625043f0024546b`.
Two 3,670-byte CFE outputs removed and absence verified.

PostgreSQL uses the already approved small independent synthetic graph
replay. Each profile saves all three local roots with explicit and
implicit selection; every packed/unpacked element and complete CFE
layout match. Whole SQL data/catalog snapshots equal around every save
and refusal. The independently bound binary and frozen graph are unchanged.
Manifests:

- 27: `e123bacc9993ee74b574cdba54e1c7d26312e6cb796208ea4252f1cc8924d964`.
- 85: `96038888b41468a8b939e60fd7cbf847e3cfd868a5ce730277f028cf8005b6b1`.

Both owned 10,729,151-byte databases dropped with catalog and physical
absence; 19 immediate cleanup cycles/profile removed all scratch and CFE
outputs. Invocations of native ibcmd: zero. This proves exact stored logical
payload bytes, not native outer container timestamp/layout byte parity.
MSSQL populated success remains open.

The same sealed candidate also passed two **missing-only MSSQL controls**
on fresh own-created compact main fixtures (no extension seed/helper).
Both fixture main imports/applies succeed. The new CFE-save reaches the
actual local SQL Server adapter, refuses the missing name with exact
confirmed transaction rollback and stdout/stderr; complete SQL row/catalog
postimage is unchanged and no CFE exists. This tests the real adapter on
both profiles, not positive save of an installed extension:

- 27: manifest `fa09d649b741b58144bfebee15573cac6e0c99003ede744c793c85a210c9316e`,
  case `2188d53a0edf1881ea9a096f9b17152cc48a5518034cd4f67872e63cb8cc2ca5`.
- 85: manifest `2285f639753d95f482eb74c1a85e3fc635c8d397ba985bcd9a44d9bb24c24428`,
  case `d4d6ba4265b2b91c97a1a6d58486c1ab5a5f8bc5b76e8ab60272f6dea93598c3`.

59 command/custody/census steps per profile; both owned 67,108,864-byte
SQL databases dropped, physical directories absent, scratch complete,
source fixture and executable unchanged. No native invocations.

## Tested production building blocks; do not equate them with live writes

- The authored unsigned creation graph uses typed default descriptor
  identity and exact closed CAS; six profile/purpose combinations match
  independently measured normalized root/role descriptors, render complete
  source and reject corruption. No registry row, opaque descriptor, epoch,
  licensing or application security state is authored in a database.
- Complete batch preflight (7/7 tests) binds full local registry census,
  storage graph, exact preimage/generation, same-address byte identity,
  portable names and one complete typed ConfigCASSave postimage. It refuses
  late invalid children before returning a plan. Physical commit and
  independent per-operation compiler context still need implementation.
- The Source CFE manifest rewrite validates all original content digests,
  preserves the original header and descriptor bytes, rewrites only the
  typed content mapping, rejects mixed main/extension service inventory,
  and uses cancellation-aware large span scanning. Four targeted tests;
  this primitive is not a switch of the public CFE load path. Global
  compiler state also includes form-writer constants caches and skipped
  diagnostics; resetting only one global is not an atomic-batch solution.
  Isolated own offline worker and Source contextual exporter are next.

Independent ordinary-identity audit of the four retained SQL creation
controls and two initialized File main controls did not locate the first
base-shared extension metadata UUID in the known registry ID, database
copy ID, DBNamesVersion or log identities. It is shared across ordinary
peers and independent of those values. SQL Server rowversion does not
determine initial inner epoch by subtracting one; File birth has a distinct
physical contract. Database-copy initialization also differs across
backends. Do not guess new registry metadata or use an alternate direct
seed to evade a restricted test helper. Persistent extension create/delete
and nonempty MSSQL parity require a measured lawful acceptance witness.

## Verification

Failing-first save parser, absent batch planner, absent unsigned graph
and absent Source manifest rewrite tests fail as intended. Final exact
root run 21/21 library + 22/22 integration; changed crate libraries 14/14,
batch integration 7/7, targeted Clippy all-targets -D warnings, fmt, strict
OpenSpec and physical-adapter policy passed. The policy refactor moves
generic OS path validation to core and the storage name to schema:
493 old baseline records preserved, only one new empty record.
Independent review approved every increment. No full CI/merge acceptance
is claimed while the issue remains open.

The CLI help was subsequently corrected to describe the measured active
CFE scope and explicit unsupported-operation refusal (no fallback);
its targeted test passes. These later source changes are help/evidence
only and do not change the tested product storage/SQL route.

## Cleanup

Six owned MSSQL databases across the fixture comparison, corrected matrix
and missing-only CFE controls were dropped (67,108,864 bytes each), all
physical directories absent. Two prior unbound diagnostic XML outputs
(37,610 and 38,752 bytes) are retained with documented missing deletion
identity, rather than re-adopting them after a refused validation.
All successful fixture exports, empty bundles, sentinels and scratch were
removed; both File CFE outputs and all PG CFE outputs removed. Three
temporary source worktrees retired after source integration. Previous
tested executable (143,801,344 bytes) removed once the new seal was
verified. One shared build target (3,259,820,515 bytes / 3,849 files) and
empty TMP removed with exact owner/path/link/process checks; both absent.
Only the exact live-tested 30ca candidate (143,974,912 bytes), compact
reports/scripts and the two small diagnostic outputs are retained.
F free immediately after cache removal: 259,975,475,200 bytes.
