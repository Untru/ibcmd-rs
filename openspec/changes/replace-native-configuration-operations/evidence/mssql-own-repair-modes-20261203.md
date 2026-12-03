# SQL Server sealed-candidate repair mode matrix (#817)

Candidate `26322258d0a63485b917dcc0957e77acccf45881` (clean), SHA-256
`ce34512ea55ce1dc4d1b2b4cb676d642be6a69bf8a3046dac2837f8877e9aa2d`.
The native references are the exact actual-mode matrices in
[`mssql-native-repair-20261203.md`](mssql-native-repair-20261203.md), and
default-mode restored first publications including byte-identical source
exports are recorded in
[`mssql-own-repair-continuation-20261203.md`](mssql-own-repair-continuation-20261203.md).

## Genuine Status 200 candidate matrix

Each executed mode has its own checksum-verified disposable clone of the
original genuine native interrupted database. Repair is compared with the
full native postimage, including all physical row headers and complete SQL
catalogue. Alternate-mode replays also run the independent native check
against the repaired copy and repeat that exact own mode, asserting every
raw retained row and catalogue entry remains unchanged.

| Platform | Mode | Result | Immutable candidate manifest SHA-256 |
|---|---|---|---|
| 8.3.27.2214 | default | exact + own check + continuation/repeated apply | `e52979510a013f7cc3a9889f25e8b4136f2ceb5146a898a0fe20f3565e032566` |
| 8.3.27.2214 | `--commit` | exact + check0 + repeat0 unchanged | `d470dfb3cac12f743d299ce888bbbd848d6e0cb60388544759d3633b7dc18c43` |
| 8.3.27.2214 | `--rollback` | exact + check0 + repeat0 unchanged | `dc27e351705922267b9ac25b8dc1175d6c7062f31dd582ce7bdfca63e3578a3b` |
| 8.3.27.2214 | `--fix-metadata` | exact + check0 + repeat0 unchanged | `683a31e00e1f66992eaa8413f3d9621cd9b6a33959278e0a1f57a0bedb6dbb72` |
| 8.5.1.1529 | default | exact + own check + continuation/repeated apply | `e030fd93fc7dd2a61dcc095fd624bf87f4e538eed269b6ad7051d965c62859b3` |
| 8.5.1.1529 | `--commit` | exact + check0 + repeat0 unchanged | `652700232d66b8495ae5898871176f01bcfaac5a4d557b07f0cf56e844088a83` |
| 8.5.1.1529 | `--rollback` | exact + check0 + repeat0 unchanged | `ce0d5a13d078201ef0d105c85280fb58f3056cfb60baf09455a56e6b62c59fdd` |
| 8.5.1.1529 | `--fix-metadata` | exact + check0 + repeat0 unchanged | `652700232d66b8495ae5898871176f01bcfaac5a4d557b07f0cf56e844088a83` |

All eight actual Cartesian combinations are now completed; the joint 8.5.1
receipt contains two independently restored databases. Default-mode cases
also have their complete own continuation and repeated ordinary apply.

## Status 100, compact missing descriptors and invalid service records

Restore one owned compact database per **state**. Because every native mode
in these states has an exact no-op or refusal result, run each of the four
candidate flags and each same-flag repeat on the unchanged original physical
preimage. Compare all raw rows and complete catalogue after *every* command;
stop immediately if anything changes or the exit does not match the native
oracle. This avoids four redundant restores of a state which is proved
unchanged after every command. Also run native-free `config check --force`
on each state, compare check outcome with native and prove no persistent
write. A missing active descriptor is deliberately detected by check, not
recreated by repair.

| State | Expected native repair/repeat | Expected native check | 8.3.27 actual four flags and repeats | 8.5.1 actual four flags and repeats |
|---|---:|---:|---|---|
| Settled applied | 0 | 0 | 4/4 exact; check0 | 4/4 exact; check0 |
| Missing active descriptor | 0 | -1 | 4/4 exact; check-1 | 4/4 exact; check-1 |
| Missing staged descriptor | 0 | 0 | 4/4 exact; check0 | 4/4 exact; check0 |
| Malformed deleted list | -1 | -1 | 4/4 exact refusal; check-1 | 4/4 exact refusal; check-1 |
| Malformed dynamic history | -1 | -1 | 4/4 exact refusal; check-1 | 4/4 exact refusal; check-1 |
| Native first preparation before apply | 0 | 0 | 4/4 exact; check0 | 4/4 exact; check0 |
| Genuine interrupted native structure phase, `.new` clones | 0 | 0 | 4/4 exact; check0 | 4/4 exact; check0 |

The 8.3.27 grouped manifest SHA-256 is
`ab4528c46bc03dfc090ef564a06875e26e7b785b88ab8e8e77dcc45f18231f72`;
the 8.5.1 grouped manifest SHA-256 is
`ce3259dbc177eae1a0d049a222aa57bb0c6485c69d7c5ba0c41609e80c08811c`.
Together: 56 actual state×mode results and 56 same-mode repeats, each exact
unchanged complete physical row/catalogue snapshot, plus fourteen own
checks matching the native oracle and leaving the preimage unchanged.
All fourteen owned databases were verified and dropped after their final
snapshots. No candidate flag case was inferred from shared dispatch.

## Actual destructive/visibility rejection controls

On independent disposable restored copies of the genuine Status 200 inputs,
modify one narrowly chosen physical precondition. The repair command must
refuse without changing any physical row or catalogue entry. A separate
settled-state control uses a SQL row filter that conceals the configuration
from the reader; after refusal remove only the lab filter and compare the
full *unfiltered* physical preimage as well. These are safety controls,
not assertions that native repair has the same conservative admission.

| Control | Actual rejection reason | 8.3.27 | 8.5.1 |
|---|---|---:|---:|
| Unowned additional pending relation | physical catalogue census differs | pass | pass |
| Modified application value in a pending generated seed | unclassified initial seed row | pass | pass |
| Additional pending index | pending index inventory not a planned prefix | pass | pass |
| Changed ordinary core definition | measured native-create catalogue signature differs | pass | pass |
| Row-level policy concealing Config | unrepresented dependency/physical feature | pass | pass |

All ten cases returned nonzero and the complete raw state and catalogue
were exactly unchanged. For both row-filter cases the unfiltered preimage
after removing only the test policy also matched in full. In several SQL
`THROW` cases the client conservatively reports an unknown transaction
outcome, rather than claiming rollback without a confirmation; the retained
independent snapshots establish the actual unchanged result.

Receipts:

- 8.3.27 initial four controls SHA-256
  `e793361444adfd8e73c5bc05cb8935b4d8cb2ea42b8c1e830fb099754ca8e801`.
  The fifth setup in that harness failed before the candidate ran (SQL Server
  batch binding of the newly created test function); it is not counted.
- 8.3.27 corrected row-filter-only control SHA-256
  `dda04be49ca2a18ffa5350e34e6cbd39d4b87f21a747c0a0dcdab201dc240666`.
- 8.5.1 completed five-control matrix SHA-256
  `cbd74b2eab0ada8ef7894b35a65eb37a01d160e3ce18bd14700f92ba917b36ae`.

All disposable test databases, including the failed setup copy, were
verified and dropped after their final snapshots. The raw witnesses are
retained outside the repository.

## Genuine persisted Status 500 refusal

The same sealed candidate was run on one independently restored genuine
native Status 500 preimage per supported profile. Every mode was measured
against the exact frozen native refusal oracle. Default, `--commit`,
`--rollback`, and `--fix-metadata` each returned -1; each same-mode repeat
returned -1, and own `config check --force` returned -1. Full physical
service rows and the complete normalized catalogue were exactly unchanged
after every invocation. The 341 / 358 pending NG relations and native
commit marker remain; no unmeasured recovery transition is inferred. Both
disposable databases were verified and dropped.

Receipts: 8.3.27.2214
`3befec4e1062dff51de3f1a8c14de8df3fe4c0eef0376a7dc72ce644fa7f31ba`,
8.5.1.1529
`c92f6d13153a3798b78c5b4c87877e642232be00a3f64104ebcf6df1cbc51650`.
Together 8/8 refusal cases, 8/8 repeat refusals and 2/2 check refusals,
with exact raw preimages preserved. This covers the measured Status 500
class only, not an independently persisted Status 400 or other save state.
