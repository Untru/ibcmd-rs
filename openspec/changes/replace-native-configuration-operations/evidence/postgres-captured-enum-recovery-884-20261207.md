# Captured PostgreSQL Enumeration repair and continuation (#884)

Base: `fa8a3b88d4a416be39681d8ed07bdd91eff28696`.

## Independent preimages

The retained clean-room Enumeration recovery witness from 2026-12-03
contains both the interrupted early data phase (two empty NG relations) and
the interrupted late commit phase (one empty NG relation and one containing
three generated values). The historical source consists only of a configuration,
two Enumeration descriptors and a language. The retained run index SHA-256 is
`3afd0c3dd00aee58e1f3621f02c98ffe399b40b8ce31919dd773628e3a69e5f2`.
Both individual manifests (`63670ed3014a3581a8cf72e4fc3c38d069a50ab630b85a4f7a28310d18549c1f`,
`6b079ffa7aee0bfad08f762c5272bfc390b3fe332b191a9714c8420d2519625e`) and each
dump were rehashed. All four captures were actual status-200 interruptions.

| Profile | Cut | Immutable dump SHA-256 | Pending records | Recovery / resume |
|---|---|---|---:|---|
| 8.3.27.2214 | data | `15f4dcdc11d16bbc9b4c491ff76ef95262d30509287951feaca2cb9d723c3a8a` | 0 | PASS |
| 8.3.27.2214 | commit | `3bcebbb228e505b9f560ce4798c657e54e628c7c7a5f31b4f33d123e891b3b90` | 3 | PASS |
| 8.5.1.1529 | data | `82a08fe62695d41e45fc201908771c0b56eb6aa45cfd0033d3ddd5e82ce274d3` | 0 | PASS |
| 8.5.1.1529 | commit | `7dbf1125d975d2656489428d86f5ffed7d6845f920a44fa20d5f6b420b463eb4` | 3 | PASS |

The separate historical storage measurement index SHA-256 is
`5f568238ecd124d5385fc008071d0438d8ff17e6ae62e6ea485dba8b909a0501`.
Only the populated 8.5.1 reference column and corresponding index-key
storage discriminator can differ from the empty typed witness (`plain`
instead of `extended`). The witnessed catalog comparison preserves all
other fields, including constraints, exact key expressions and storage.
No raw dump, application descriptor, opaque payload or connection secret is
committed.

## Actual loopback PostgreSQL acceptance

Rust 1.95.0, locked offline, three build jobs, development and test debug
information disabled, no native 1C executable invoked. PostgreSQL restored
each hash-verified capture into a new disposable template, then the ignored
integration test cloned it to a unique owned database. The test executable
ran with empty `PATH` and the explicitly selected exact profile. The restored
template and original capture stayed outside the candidate write set.

On base production code with the new live test, the genuine populated 27
capture failed with `unrepresented PostgreSQL recovery seed cohort` (exit
101). The candidate accepts only the exact schema-owned ordinary Enum class
and verifies the complete typed generated multiset before dropping a
populated pending relation. A complete prospective DBNames/SI proof is
required for populated data; unsupported seed groups (including Constants),
unknown states and the previous refusal boundaries are retained.

Each positive case asserts precisely two pending relations removed, exact
retained Config, ConfigSave, Params, Files and DBSchema, and modification
only of the two intended SchemaStorage markers. The eight staged physical
parts remain intact. A repeated repair retains the exact repaired snapshot;
own apply recreates the two tables and seven active parts, empties the stage,
verifies its recovery artifacts and restores all three ordered Enum values.
In each populated case, the exact final reference IDs and order values agree
with the captured pending rows. Both repeated apply and repeated repair
preserve the exact output. The final 85 commit capture was separately replayed
with two negative controls: deleting one generated value or changing its
ordinal made repair refuse, preserving both NG relations, every physical
service row and the independently changed data. The same run's positive
control passed again. The three-control test executable SHA-256 was
`28a34137ea372bc0aad97d9ff3707365a6817426ad7b0a2b95ccea10fdd4f5a0`.
The final source names the two storage protocol discriminants and checks
clone-name absence before acquiring its cleanup ownership. The final exact
test executable SHA-256
`fd10b6e8ba984af754826e838a8feb85a327a88d1a7b79f75ddc0d8480a767f1`
repeated all three 85 controls successfully (3/3, exit 0).

Reproduction: restore the independently hash-verified dump to an explicitly
owned local `ibcmd_…` PostgreSQL template; configure the existing
`IBCMD_RS_PG_TEST_*` connection environment and `IBCMD_RS_PG_TEST_PROFILE`
(`83` or `85`), plus `IBCMD_RS_PG_TEST_REPAIR_ROWS` (`0` or `3`). Compile
`cargo test --locked --offline -p ibcmd-config-apply --test postgres_first_live --no-run`,
then run the resulting test executable by absolute path with empty `PATH`:
`first_repair_resume_and_preserve_captured_enums --ignored --nocapture --test-threads=1`.
For a populated capture, filtering `captured_enums` runs the two refusal
controls and the positive control. The test owns only its clone; the runner
owns and removes the restored template. The last two legacy opt-in tests
plus these three explicit live controls remain ignored by default.

An independent read-only `infobase config data-separation list` smoke was
also run on both already recovered late-capture databases with the exact
base master executable SHA-256
`a8e5e6e47ba3f89c0bb9f4e123fbc674056dd3085a38465823ada030398cb4c2`
and empty `PATH`. Both returned exit 0, stdout 0 B, stderr 0 B; Config=7,
ConfigSave=0, Params=23, Files=4 and the complete held configuration snapshot
was identical before/after. This checks only the zero-declaration case for
#882 and does not test populated separator declarations or tenant data.

## Scoped regression gates

| Command / control | Actual result |
|---|---|
| `cargo test --locked --offline -p ibcmd-config-apply --lib postgres_apply::repair -- --test-threads=1` | 6/6, including exact generated Enum admission and unsupported Constant seed refusal on both profiles, ordinary held rollback protocol and storage-property negative control |
| `cargo test --locked --offline -p ibcmd-config-apply --test postgres_snapshot_protocol -- --test-threads=1` | 23/23 |
| `cargo test --locked --offline -p ibcmd-config-apply --test postgres_existing_protocol first_accumulation_split_seed_is_verified_inside_held_postgres_transaction -- --test-threads=1` | 1/1 (ordinary publication regression, both profiles × seven wire cases) |
| `cargo clippy --locked --offline -p ibcmd-config-apply --all-targets -- -D warnings` | PASS |
| `cargo fmt --all --check`, strict OpenSpec 1.6.0 validation, physical-adapter policy guard, `git diff --check` | PASS |

The first targeted unit run passed 5/6 and stopped at a missing local
FunctionalOption descriptor needed by the Constant control; copying the
two exact pinned fixture fragments fixed the harness and the whole targeted
run passed. The first policy invocation caught naked PostgreSQL storage
discriminator comparisons; the final implementation names the documented
catalog values and the original, unchanged baseline then passed. The
full integration merge gate remains an integrated-candidate check.

## Immediate resource cleanup

All originals were rehashed after the last use and their SHA-256 values
still match their independent manifests. Each restored template was
dropped after confirming zero active sessions, and the test-owned child
clone was checked absent. The restoration used distinct names:

| Restored template name suffix after `ibcmd_884_parallel_` | Test-owned clone(s), after `ibcmd_884_` | Restored template bytes directly measured |
|---|---|---:|
| `red_20261207_83` | `76f34184c57f4d62ac3c0ee0ec11a618` | 10,835,647 |
| `green_20261207_83_commit` | `7db28671705b4ca491638f33aea3fd8f` | 10,835,647 |
| `green_20261207_85_commit` | `ba129ad55609468e8338b00761c7f905` | 10,835,647 |
| `green_20261207_83_data` | `f20b27bcff924f2abcbb55bdadc7dd4e` | 10,811,071 |
| `green_20261207_85_data` | `e125a42b28634c81b1288e9103b98da4` | 10,650,127 |
| `final_20261207_85` | `cb798981212f4359a3d14e4bb5fa8201` (10,835,647 B), `cfe0e7e1137045c0b304e9c6ace6db89` (10,835,647 B), `c4b76dc556ea421d9fc816cbfc5cbebe` (10,892,991 B) | 10,835,647 |
| `attest_20261207_85` | `9847d8e14e904191aa62fc4fa733d372` (10,835,647 B), `d397821788e34f25b28061c142a6249b` (10,835,647 B), `ea8a6cfb977441b786823049adb5f0da` (10,892,991 B) | 10,835,647 |

The first five clone sizes were not independently measured just before
their Drop cleanup; the owning templates' measured sizes are reported
instead. All eleven clone absences and all seven template absences were
verified. The tests deleted their recovery artifacts before returning;
the remaining empty unique run roots were separately checked and removed.
The initial combined compile cleanup command was denied by the execution
policy; the zero-byte `compile-tmp` directory was observed empty and no
policy bypass was attempted. The sole owned target remains only until the
last immediately planned verification and is released in the handoff.

Representative measured free bytes (C, E, F), before/after each later
directly measured live cycle:

| Cycle | Before | After cleanup |
|---|---|---|
| 83 early | 20,386,652,160 / 270,641,979,392 / 256,494,362,624 | 20,386,562,048 / 270,649,307,136 / 256,424,218,624 |
| 85 early | 20,390,465,536 / 270,649,143,296 / 256,381,677,568 | 20,359,950,336 / 270,665,920,512 / 256,262,299,648 |
| 85 positive/negative replay | 20,392,742,912 / 270,665,154,560 / 255,559,958,528 | 20,385,484,800 / 270,697,783,296 / 256,804,573,184 |
| 85 final exact replay | 20,078,800,896 / 270,713,794,560 / 256,260,034,560 | 20,063,838,208 / 270,747,189,248 / 256,260,014,080 |

Other concurrent worktrees account for unrelated drive free-byte changes.
The temporary pinned descriptor copies for unit/regression gates were
verified against Git pin `e059932b527bc6e7e3f33916a30c225039076588` and
removed immediately: 10 files (31,195 B), 12 files (33,684 B), 4 files
(18,454 B). All corresponding temporary roots were absent after cleanup.

## Independent review corrections

Review of `90d923893bbd31e094e6582b723622999e494a28` found two completeness
gaps in the newly admitted late cohort. A live late 27 negative control with
all three expected records missing returned a successful rollback rather
than refusal (RED, exit 101 from the test assertion). A typed synthetic
late-schema control omitting the nonempty Enum relation likewise reached the
new `late missing seeded declaration must refuse` assertion (RED, exit 101).
The exact prospective book/SI now requires every planned initial Enum group
in the pending declaration, and every late group is checked for its exact
multiset independent of the actual count. Early generations still require
empty pending relations.

The final test executable SHA-256
`711f68946e73f0d483c7a771942227a4d50c46be797736a71542d006bd858729`
was run with empty `PATH`. The complete four-cell recovery matrix passed
again. The late capture on each profile additionally passed all three
negative controls (changed order, one missing value, all missing values),
preserving both pending tables, every retained service row and the actual
pending rows as they were at refusal. Results: **10/10** real controls
(four positive and six negative), **6/6** targeted repair unit/protocol
tests, including the independently omitted late declaration refusal on
both profiles. OpenSpec strict validation, unchanged physical policy,
format and `cargo clippy --locked --offline -p ibcmd-config-apply
--all-targets -- -D warnings` all passed on the review correction.

All additional owned template and clone identities were checked absent
after each cycle. The templates were approximately 10 MB each; the exact
admission size and clone cleanup receipts follow.

| Template suffix after `ibcmd_884_parallel_review_` | Clone suffix(es) after `ibcmd_884_` | Template bytes |
|---|---|---:|
| `red_83` | `b25285efab8a4901b90bca1a485de1c8` (RED; size not recovered after panic cleanup) | 10,835,647 |
| `green_83` | `6724050b5e30433684fc2a41c45abf5f`, `8c4b885eaac0447e886fb6c56cc539af`, `d377d53ba65a4066a92404e53ea979de` (each 10,835,647 B); `d85a3e19284b462fb8a8d5afdfca90fc` (10,892,991 B) | 10,835,647 |
| `green_85` | `589b260ea66148ce85f6bf34ccdc365b`, `814fa5be0df74b02a3c3e319c30496f2`, `3d679513aba94e58ac235aa2dedf1800` (each 10,835,647 B); `66aeaa3f9f6d45a181028f2870830111` (10,892,991 B) | 10,835,647 |
| `data_83` | `a1fc7fb3dec045d2b33028ae04ff6563` (10,892,991 B) | 10,811,071 |
| `data_85` | `fc4c9fe294744e62889f89a6f7bd112c` (10,892,991 B) | 10,650,127 |

Every test scratch was checked empty after its Drop guard then removed.
Two temporary copies of 12 pinned descriptors (33,684 B per cycle) were
removed after the RED and GREEN unit cycles, each with absence checked.
The first worktree/target were already retired before the independent
review's correction: 106,767,411 B and 1,185,923,798 B respectively;
both exact paths were absent (including the earlier empty compile root).
Free bytes C/E/F across the additional live cycles:

| Cycle | Before | After cleanup |
|---|---|---|
| 27 all missing RED | 20,142,092,288 / 270,763,102,208 / 259,468,148,736 | 20,137,697,280 / 270,762,512,384 / 259,366,723,584 |
| 27 late 4 controls | 20,080,324,608 / 270,762,393,600 / 257,843,286,016 | 20,078,432,256 / 270,793,588,736 / 257,843,212,288 |
| 85 late 4 controls | 20,075,483,136 / 270,793,588,736 / 259,303,272,448 | 20,077,645,824 / 270,490,644,480 / 259,185,999,872 |
| 27 early | 20,087,443,456 / 270,491,422,720 / 259,198,054,400 | 20,072,087,552 / 270,507,675,648 / 259,122,425,856 |
| 85 early | 20,083,720,192 / 270,507,675,648 / 259,106,799,616 | 20,080,893,952 / 270,523,928,576 / 259,049,254,912 |

## Scope remaining

The four genuine captured Enum cycles extend the previously accepted empty
ordinary PostgreSQL proof. They do not claim EDS (the retained separate
compact Catalog/Document/EDS captures require the unported EDS allocation
and registry proof), other seed cohorts, SQL Server interruption, later
generations or full #884 acceptance. No database credentials, roles,
licensing, security settings or runtime tenant records were modified.
