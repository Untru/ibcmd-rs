# Own-only SQL retained registry matrix (#817)

The independently frozen registry cohort is still the source and identity
reference. At `b99326c6d50206fd1d92da0ebbf99d90d6d744e8` the own-only
SQL driver rejected `--matrix retained` at argument parsing: only `roles`
and `common-forms` were selectable. The legacy native SQL driver's writing
entry point remains disabled. The new choices `retained`, `membership` and
`registry` use its existing verified custody and snapshot helpers, but
only the hash/commit-bound own configuration executable can perform source
operations; there are no native process invocations.

The first new scope covers nine retained descriptors on 8.3.27.2214 and
ten on 8.5.1.1529 (PaletteColor is 8.5-only). The second covers both
directions of the isolated registry-only membership cohort on each exact
profile. In combination:

| Profile | Retained | Membership | MSSQL + PostgreSQL |
| --- | ---: | ---: | ---: |
| 8.3.27.2214 | 9 | 2 | 22 |
| 8.5.1.1529 | 10 | 2 | 24 |
| Total | 19 | 4 | 46 |

These are ten distinct descriptor families, not every remaining family of
the full #817 objective. Each case checks the sealed File seed, independent
source and export digests, the exact controlled edit paths and hashes,
first own SQL publication, unchanged unrelated source paths, ConfigSave-only
staging, full applied XML roundtrip, reverse source replay and no-op repeat.
All nonservice tables, complete physical catalog and DBNames must match.
Retained descriptor properties require exact packed registry bytes; membership
requires a changed forward registry and exact complete inflated inverse,
recording packed inverse separately. The complete raw ConfigDumpInfo digest,
generation changes and hierarchical name/id/version-presence census are
recorded rather than treating generated metadata as absent. Independent
membership projections require exact 36→60 / 71→47 entries on 8.3.27 and
36→63 / 74→47 on 8.5.1. All original evidence is immutable and full native
source parity is not implied by preserving unrelated own baseline bytes.

Executed read-only dry-run of the new combined selector with the previously
sealed `0f7bb6a1b96cc2c871154946e4240e8e36976354` candidate (SHA-256
`6e9037abf1a61eb5761df4965ff960f81059b92b043bb11656412a9cefab06e5`):
all 23 profile/case plans validated, 46 backend cases scheduled, zero
native invocations. Read-only compatibility dry-runs for `roles` and
`common-forms` each validated two PostgreSQL/profile cases. The new
`python -B tools/test-own-retained-registry-sql.py` passed the seven initial offline
checks (including malformed/duplicate ConfigDumpInfo identity, generation
and exact/recompressed/incomplete registry distinctions); the existing
`python -B tools/test-native-retained-registry-sql.py` passed 7/7.

Use the exact current sealed binary for actual runs:

```text
python -B tools/own-retained-registry-sql.py --matrix registry --backend all --binary <sealed-ibcmd-rs.exe> --binary-sha256 <sha256> --commit <exact-commit>
```

Add `--execute --confirm-owned-targets` only after the coordinated F: lab
lane is available. The full selector needs 3,841,982,464 bytes above the
20 GiB reserve; at preflight F: held less than 16 GiB. The candidate
sha/commit used for planning is not a claim of the latest production build.
The dry-run itself created no new database, native source action or lab
scratch.

After the lab reserve was restored, the controlled real EventSubscription
retained-property cycle on 8.3.27.2214 passed on both SQL backends with
that sealed candidate, including 71 exact ConfigDumpInfo identities,
unchanged packed registry, full reverse XML, DBNames, nonservice records,
physical catalog, and no-op repeat. PostgreSQL first refused a temporary
catalog-lock conflict with an unchanged preimage. Its subsequent successful
run and the MSSQL run have independent receipt digests recorded in the
[immediate cleanup evidence](immediate-disposable-scratch-cleanup-20261204.md).
The other 44 actual registry cases and full family acceptance were still open
at that first execution point.

## Completed own-only registry matrix, 2026-12-04

Sealed build `541148c9fcd47fd4f8596ed2cfcc77a8ea89774c`, executable SHA-256
`3fb53440cfb65f645af9882b37118e398b041829fcae6da8e51fdc74cb030839`.
The registry selector completed all 46 SQL cases with zero native invocations.
Its immutable manifest digest is
`3bba2f65d1fac5e7d03d288d564949aaedb4432422c4dbf6d0ebee265a9194ae`.
Each completed success includes source identity, physical/schema/data, full
reverse and no-op repeat checks under the selector's recorded comparison mode.

| Backend | Platform | Successful / attempted |
| --- | --- | ---: |
| MSSQL | 8.3.27.2214 | 11 / 11 |
| MSSQL | 8.5.1.1529 | 10 / 12 |
| PostgreSQL | 8.3.27.2214 | 11 / 11 |
| PostgreSQL | 8.5.1.1529 | 12 / 12 |

The two MSSQL 8.5.1 failures are `root-leaf-registry-only-add` and
`root-leaf-registry-only-remove`. Import prepared the changed root descriptor
but copied the active `version` feature list; own apply rejected the stage:
`staged version does not match the PaletteColor feature transition`. Both
refusals preserved the exact preimage. The MSSQL bulk stage needs the same
typed version projection already used for File and PostgreSQL, without weakening
apply admission. All 46 candidate databases were dropped and verified absent;
all 46 scratch cleanup receipts are complete (387,160,476 bytes removed,
no retained scratch). Compact manifests and diagnostic receipts remain local.

The corresponding sealed File replay completed all 23 profile/case plans,
including complete ConfigDumpInfo identity and forward/reverse/no-op checks.
Its immutable manifest SHA-256 is
`e727a6471c5d74815bd4d6dd3a9e5236844ac6e3abe5ebc7d62937f5dd6eb75c`.
On 8.3.27.2214, 11/11 logical (9/11 strict); on 8.5.1.1529, 12/12 logical
(10/12 strict). The four membership inverse cases restore the complete
inflated registry and exact XML, but not the packed compressed bytes. This
distinction remains a recorded limitation, not an exact packed inverse claim.
All 23 retained-source identity censuses and cleanup receipts complete;
223,547,773 bytes of own temporary files removed. The runner intentionally
returns nonzero while any strict inverse check differs. These are own-only
results, not a declaration of current native physical equivalence.

## MSSQL feature-version staging regression

Failing-first SQL builder test on the old stable-copy route:
`bulk_stage_projected_version_must_not_copy_the_active_version` failed with
`a prepared version row must replace the active version, not copy it`.
The source adapter now derives the transition from the active root pointer,
complete active and prepared descriptors, and the original service version
using the shared `project_palette_version` model. The independently prepared
`version` row participates in the same bulk row inventory, guarded transport,
snapshot and publication checks as the other staged rows. The `versions`
index remains separate; an unrelated root-less edit performs no extra service
reads. If membership is unchanged, both stable rows are copied as before.
The SQL builder refuses unexpected root/version entries, and counts exactly
the stable rows that must be copied under the existing transaction guard.

Local verification (no native executable):

- `cargo test --locked -p ibcmd-sql --lib`: 46 passed, 0 failed.
- `cargo test --locked -p ibcmd-rs --lib stage_version --no-default-features`:
  2 passed, 0 failed; generated closed 8.5.1 descriptors prove both transitions,
  unchanged membership, stale feature refusal and malformed packed input refusal.
- `cargo test --locked -p ibcmd-rs --lib bulk_stage --no-default-features`:
  4 passed, 0 failed; the projected version is a replacement, not a registry
  member, and the original per-row transport/guard invariants hold.
- `cargo xtask check --base 541148c9fcd47fd4f8596ed2cfcc77a8ea89774c`:
  all four steps passed (format, workspace-crate Clippy, root compile check,
  affected SQL crate tests).
- `python -B tools/test-own-retained-registry-sql.py`: 11 passed, one
  Windows symlink capability skip, zero failures.
- Physical-adapter policy guard and strict OpenSpec validation both passed.

The exact clean `0c8b470d5625b362b4c8a9dba25940da4d14edfd` candidate was
then built with the `iter` profile and sealed (SHA-256
`edf34855a1e85dd7c1821dbb48504d80817ca5d3133b0bf3772b4273580f877a`). The
targeted native-free MSSQL matrix passed **5/5**:

| Profile | Case | Result |
| --- | --- | --- |
| 8.3.27.2214 | `root-leaf-registry-only-add` | pass |
| 8.3.27.2214 | `root-leaf-registry-only-remove` | pass |
| 8.5.1.1529 | `root-leaf-registry-only-add` (previous refusal) | pass |
| 8.5.1.1529 | `root-leaf-registry-only-remove` (previous refusal) | pass |
| 8.5.1.1529 | `retain-palette-change` (unchanged membership control) | pass |

All five include forward and reverse full source/metadata identity, exact
DBNames and preserved schema/nonservice data, successful no-op repeat, exact
inflated and packed inverse registry bytes, and complete ConfigDumpInfo
identity proof. No native process was selected. Immutable retest manifest
SHA-256: `bfaf70e7ce6473d32c3d767ef99f3c24aae0241c9e06d6d29bb19535cb554234`.
All five candidate databases were dropped and absence verified; scratch
cleanup completed for all five, removing 40,146,422 bytes. The old two
refusals remain immutable evidence, not overwritten by the successful rerun.
Together the baseline and targeted retest provide passing evidence for all
46 planned SQL scenarios across the two explicitly identified commits;
this is not a claim that all 46 were freshly rerun on the later commit.
All eight applicable PR checks passed on `0c8b470d5` (five conditional jobs
skipped). No gate was changed.

The development and iteration build profiles were cleaned independently
once their immediate validation/rebuild cycles ended. With the exact owned
target, no reparse points and no active consumers verified, Cargo removed
42.7 GiB (dev) and 9.0 GiB (iter) of build artifacts; observed free space
increased by 34.60 GiB and 8.22 GiB respectively. The sealed candidate is
outside that target and its SHA-256 was rechecked after cleanup. Subsequent
lab cases use the sealed executable, not the removed build cache.
