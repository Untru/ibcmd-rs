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
The other 44 actual registry cases and full family acceptance remain open.
