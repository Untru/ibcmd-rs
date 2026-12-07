# Initial Constant and FunctionalOption — #894

Exact base `aad4a088553313f965c1bc90f1d3ac4b35e99925` includes #889
and #892. Initial RED `404b1f292c0b2707bf4515078488c42ae299540c`,
implementation `e2d9dd146cf3965078dc33d5042e64d7af9b8614`,
BinaryData RED `a451959e9db130ee7700b925fad035b05ae17a05`, corrected
code `fcd3ce44dbf92697a87c41e0ebdfc30996642010`, final test candidate
`fec0df55e454949a5a6899abcd6fa76403da7325`.

The historical reviewed component `459ce1a061c86702689f4bd7ff3c8da73b5dc9fe`
and receipt `25a885256638d754a9979a27c2737424903092fa` bind 73 native
File-stage/plan comparisons, 1,168 SI comparisons, 808 typed seed cells,
73 File publication and repeat checks, and 12 historical SQL transaction
measurements. Aggregate manifest digest
`965b3655c72da780ac1a4c78519f17733aa97788e3907e95f358a01ed18ee203`.
These are the independent historical reference observations, **not fresh
native or live SQL acceptance of this component**. The scoped work uses
only the current ordinary executors and existing typed seed infrastructure.
No new dependency, native executable, live SQL connection or authorization
change was used.

## Reproducible current evidence

- Actual own File RED: the mixed ordinary stage imports and exports its
  singleton/Boolean alias/option content descriptors successfully, then
  apply exits -1 with `first-application schema/service generation for
  FunctionalOption is not implemented`. The first test attempt exposed
  fixture-only XML type-order drift; the corrected test keeps the public
  reference UUID-specific canonical type order for each profile.
- Actual own File GREEN at `e2d9dd1`: both exact builds 8.3.27.2214 and
  8.5.1.1529, XML import and own CF save/load/apply/export/repeat; eleven
  singleton relations use adjacent Const/Fld numbers and the exact
  ASCII `0x31` key, one unique ByKey entry, and independently expected
  Boolean, variable/fixed/long string, scaled decimal, empty date,
  Binary16 UUID, Undefined ValueStorage, single reference, multi-reference
  and composite default cells. Initial File backup, unrelated application
  row/index, complete staged/exported trees, DBNames, sixteen cache rows
  and repeat state verify. The earlier post-apply test-only lookup used an
  incorrect case-sensitive `_CONST` name; actual apply succeeded and the
  final lookup binds the relation's actual stored name.
  Final GREEN at `fec0df5` additionally preserves an invisible Content
  reference, stages a known non-Boolean location on a disposable File
  database, then refuses apply with the exact source file and prior backup
  unchanged on both builds.
- Independent engine checks on both profiles and both singleton-only and
  composed C/D/Enum scopes bind owner allocations, NamesTables, three
  generated identity pairs, TypeIndex, TypeSets, XDTO, direct/inverse/global
  DefinedType HelpProps and the inverse FunctionalOption content map.
  Content excludes the measured invisible DefinedType target, retains
  both option memberships for the flag, and emits visible targets in the
  registry/hash traversal. The complete Content descriptor remains in
  the stored configuration. Negative controls reject a known non-Boolean
  location, unknown location, duplicate content, nonzero ignored reserved
  field, actual history effect, nil generated identity and unknown asset.
- BinaryData correction RED: an exactly roundtripping String+unqualified
  BinaryData pattern was accepted on **both** profiles, although the
  physical VarBinaryMax shape cannot establish that its seed should be
  the measured Undefined ValueStorage bytes. The correction rejects
  that effective domain before lowering, including through the already
  admitted DefinedType resolver. Direct and alias rejection GREEN; the
  ordinary ValueStorage positive fixture remains unchanged. Typed
  singleton tests reject key/discriminator substitution, duplicate keys,
  weakened indexes and nonadjacent DBNames allocations. The prefixed
  ConstantValueManager/ValueKey lexical name tests admit leading digit,
  dash and dots when the full NCName is valid, and reject invalid names.
- The PostgreSQL synthetic loopback peer drives the **actual** own
  first-publication API on both profiles, fifteen cases per profile.
  Eight scalar singleton definitions, physical plain storage and clustered
  unique key, parameter bytes and individual INSERT receipts are verified.
  It measures complete held typed postimages, committed immutable
  artifacts, unrelated state and repeated no-stage no-op. Rehearsal,
  wrong INSERT receipt, missing/extra row, altered key, changed value
  for all eight cell kinds, and a COMMIT acknowledged as ROLLBACK all
  preserve durable preimage and relation inventory. Negative readbacks
  or DML receipts trigger rollback; an ambiguous completion retains
  recovery evidence. This is not execution against a real SQL engine.
- SQL Server synthetic first-route plans on both profiles validate the
  eight exact DML cells (including the bound YearOffset empty date),
  complete COUNT_BIG/EXPAND VIEWS proof with held target locks and
  exact key and value multiplicities; byte length and fixed-string
  padding comparisons avoid collation-equal whitespace drift. Both
  commit and rehearsal scripts close under the original ordinary
  transaction/snapshot guard; stage drift refuses, and a repeat on the
  complete portable postimage is a no-op. The actual apply orchestration
  is also exercised with a synthetic failed receipt: it reports the
  uncertain transaction failure, retains exact typed preimages and does
  not generate a destructive post-commit inverse. No live MSSQL result
  or actual T-SQL execution is claimed.

| Check | Result |
|---|---|
| `cargo test --locked --offline -p ibcmd-rs --test integration file_infobase::own_file_first_constants_and_functional_options_on_both_profiles --no-default-features -- --test-threads=1` | intended RED; initial GREEN 1 passed (6.71s; actual both profiles and XML/CF) |
| `cargo test --locked --offline -p ibcmd-restructure-engine --test bootstrap initial_constant -- --test-threads=1` | two positive/admission tests passed; intentional additional BinaryData RED accepted both profiles |
| `cargo test --locked --offline --no-fail-fast -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-config-apply --lib --tests constant -- --test-threads=1` | final targeted GREEN: 9 passed (3 bootstrap, 3 restructure, 2 MSSQL, 1 PG) |
| `cargo xtask check --base aad4a088553313f965c1bc90f1d3ac4b35e99925 --keep-going` | exact `fec0df5` 9/9 steps passed: format, workspace strict clippy, root all targets, 14 text, 314 config-apply (2 live SQL ignored), 69 restructure, 215 engine (3 ignored), 137 schema, 44 actual File integration tests; 793 passed, 0 failed. Final actual File suite 19.03s; this is an affected gate, not full merge CI. |
| Physical-adapter policy and staged diff check | passed after canonical baseline union; 373 prior records preserved exactly, two new empty production paths; no added occurrence allowances |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | initial and final contract passed |

The first raw StageIdentity, ordinary stage/storage admission and populated
pending-generation repair refusal are unchanged. Register-backed functional
options, owned forms, data-history effects, unmeasured type domains, further
seeded families, dynamic and later structural changes remain separate
increments. Issue acceptance stays open for live SQL verification.

## Owned resource ledger

Every run uses a unique `F:/ibcmd-894-initial-constants/agent-tmp-*` root,
an isolated target on F, Rust 1.95.0 locked offline, three jobs and no debug
symbols. `TEMP`/`TMP` point to the run root; actual File/CF/synthetic artifact
tests use Drop cleanup. The uninitialized fixture submodule receives only
the exact listed public XML templates whose copy and source hash equal
the project's pin `e059932b527bc6e7e3f33916a30c225039076588`. Each copied
fixture subtree and run temp was removed immediately and verified absent;
the isolated target is reused only for the next imminent check. Free space
includes independent agent activity. Reserve remains above 20 GB on C and
50 GB on F for all runs.

| Run root | Removed after run | C free before / after | F free before / after |
|---|---|---:|---:|
| `agent-tmp-spec-red` | empty directory; Node compile cache disabled | 34,282,831,872 / 34,264,334,336 | 256,712,818,688 / 256,684,036,096 |
| `agent-tmp-red` | emptied scratch; 10 XML / 29,243 B | 34,277,986,304 / 34,204,381,184 | 256,600,367,104 / 251,238,195,200 |
| `agent-tmp-red-retry` | emptied scratch; 10 XML / 29,243 B | 34,254,962,688 / 34,272,714,752 | 251,076,927,488 / 250,884,186,112 |
| `agent-tmp-green` | emptied scratch; 10 XML / 29,243 B | 33,959,833,600 / 33,958,359,040 | 251,472,953,344 / 250,005,622,784 |
| `agent-tmp-green-verify` | emptied scratch; 10 XML / 29,243 B | 33,729,048,576 / 33,727,053,824 | 250,005,209,088 / 249,829,625,856 |
| `agent-tmp-engine` | emptied scratch; 12 XML / 33,684 B | 33,720,053,760 / 33,710,653,440 | 249,856,450,560 / 247,628,009,472 |
| `agent-tmp-targeted` | emptied scratch; 15 XML / 44,325 B | 33,667,051,520 / 33,698,152,448 | 247,153,512,448 / 246,015,500,288 |
| `agent-tmp-engine-correction-red` | emptied scratch; 12 XML / 33,684 B | 33,693,786,112 / 33,689,804,800 | 246,018,682,880 / 245,961,949,184 |
| `agent-tmp-targeted-final` | emptied scratch; 15 XML / 44,325 B | 33,687,293,952 / 33,290,293,248 | 245,951,918,080 / 244,995,674,112 |
| `agent-tmp-spec-final` | empty directory; Node compile cache disabled | 33,437,814,784 / 33,183,809,536 | 242,443,370,496 / 242,379,538,432 |
| `agent-tmp-xtask` | emptied scratch; 69 XML / 179,388 B, individually pin-hash verified | 33,435,168,768 / 32,739,545,088 | 244,544,671,744 / 241,672,024,064 |
| `target` | 31,853 files / 12,621,576,530 B; `cargo clean --target-dir` succeeded and directory verified absent | 32,504,360,960 / 32,504,344,576 | 241,672,052,736 / 253,318,844,416 |

Build/test scratch is absent. The local branch commits retain compact,
reproducible evidence; the clean disposable source worktree is removed on
handoff, with the measured final removal reported separately.
