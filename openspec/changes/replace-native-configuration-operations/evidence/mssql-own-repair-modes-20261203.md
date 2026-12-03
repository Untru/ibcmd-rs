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
| 8.3.27.2214 | `--rollback` | not yet rerun on candidate | — |
| 8.3.27.2214 | `--fix-metadata` | exact + check0 + repeat0 unchanged | `683a31e00e1f66992eaa8413f3d9621cd9b6a33959278e0a1f57a0bedb6dbb72` |
| 8.5.1.1529 | default | exact + own check + continuation/repeated apply | `e030fd93fc7dd2a61dcc095fd624bf87f4e538eed269b6ad7051d965c62859b3` |
| 8.5.1.1529 | `--commit` | not yet rerun on candidate | — |
| 8.5.1.1529 | `--rollback` | exact + check0 + repeat0 unchanged | `ce0d5a13d078201ef0d105c85280fb58f3056cfb60baf09455a56e6b62c59fdd` |
| 8.5.1.1529 | `--fix-metadata` | not yet rerun on candidate | — |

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
snapshots. Remaining actual Status 200 candidate flag cases will be sealed
from the completed receipts, not inferred from shared dispatch.
