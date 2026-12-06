# Initial command groups and common commands (#901), 2026-12-06

Base `fbe516672225d39496388e39a0971ad45b4dff7d`, RED/spec
`00b98f88892dc48b214e1f29bc1ea6489ee5b5b7`, code
`ee5fb8bf1899c32c9b2915f3a81457cbe479f5fb`.
Rust/Cargo 1.95.0 (rustc 59807616e, cargo f2d3ce0bd); public
fixture pin `e059932b527bc6e7e3f33916a30c225039076588`.
No new dependency, vendor adaptation or SQL/native executable invocation.

## Measured scope and provenance

Recover only initial CommandGroup, CommonCommand and declared command
module, from historical `5e16a368a`, `31a653937`, `8ee86fe50` and
`34e6ddaf1` (historical integrated checkpoint). Historical independent
native control manifest SHA-256
`87ca22eec852a5d1fafb305372351d2697845501f3861b76f9667420a0613ef8`;
group properties
`e84d1e3df46173047aa76171242c71265e38993c976f291a702e8f6572fb6a47`;
module and opaque picture controls
`6df415f01d47a25c391d036027832455f57e69584d1ff78148b752bb6525ca0a`;
explicit parameter TypeId controls
`9f8162d15f6862ffe616d10feae5bf6ae0a3f12664e5f871e12d303285a3faa5`
and `d05f47087156d9bc5dc817b04ad3d2b8828bf609a2fb0fd4a2cbdfdc6e9d608e`.
The corrected historical replay
`2523d39a43275027ca0b3c12d7933cd079e33ce03451f191dd3a726c7fdce4a5`
matched 28 valid cases, 448 SI rows; the malformed count still refused.
Those are old measured snapshots, not new native or SQL runs.

Closed reconstruction proves equal complete stored descriptor ASTs,
not the tolerant XML projection alone. CommonCommand's registry
include-help flag is preserved (not its separate help asset), and the
schema-owned typed values retain both default and non-default properties.
E05C native insertion is commands followed by groups. Group HelpProps
insertion is after the current ordinary physical properties and before
the dependency/global tail, also for descriptor-only stages. The command
body is admitted only under the declared CommandModule route and the
existing complete raw-DEFLATE/module verifier; the shared resource route
validates picture body independently. Explicit, nonnil opaque picture
and type UUIDs are retained; unresolved group, malformed or nil explicit
UUIDs, undeclared suffixes, malformed body and extra descriptor fields
are refused. Unchanged first-publication held snapshots, receipts,
physical definitions/rows, DBNames, ordinary apply routes and no stage
no-op remain authoritative. No command help body, interface, owned
command, subsequent restructuring or dynamic publication is added.

## Actual and synthetic verification

- Original clean File RED: actual own XML import and staged export accepted
  the compact fixture but apply returned -1, `first-application schema/service generation for CommonCommand is not implemented`.
- Targeted actual File GREEN: one test passes in 15.16 s, both exact
  profiles 8.3.27.2214 and 8.5.1.1529. Three groups (default, named picture,
  opaque picture), three commands (native group, named group/shortcut/
  typed DocumentRef, explicit TypeId), one module and one named picture.
  Own XML create/import/staged export/apply/active export and own active
  CF save → fresh database/load/apply/export. Exact 17 decoded service
  payloads (16 SI plus DBNames) and schema across XML/CF, staged/active
  tree equality except ConfigDumpInfo.xml, exact per-stage module/picture
  bytes promoted, stage empty, registry/cache members and unmodified
  unrelated binary row plus verified index. Original backup equals
  preimage; repeat apply preserves 1CD/backup byte for byte. Unknown
  explicit group is staged through own import, then apply refuses with
  1CD and prior backup unchanged. No platform fallback.
- Engine targeted GREEN: 2/2 tests; public 6+16 owner cohort on each
  profile with and without C/D, exact 16 SI inventory, unchanged physical
  schema/DBNames/table definitions/initial rows. Groups-only changes
  registry, HelpProps, E05C; commands added afterward change only
  registry/E05C. Native E05C SHA-256 (both profiles):
  `af44cd373b60b6bc846a77ed90ed97d03e60acaf3a4aed81d6af576d5582b571`
  (groups only) and
  `79c40fa142ed6b95c2e8a3f39d67286c1f6c9ab8c5febabfb0ffea64132ff29e`
  (groups+commands). Shared hash order checks HelpProps (physical owner,
  group, nil global order before hash), typed command properties including
  shortcut, representation, modifies, group, explicit opaque pattern and
  picture. Negative controls: invalid/malformed/nil UUID, unknown group,
  extra descriptor field, corrupt module and undeclared command/group
  asset suffixes.
- Portable plan targeted GREEN: 1/1 test, both profiles × standalone/mixed
  ordinary C/D × File/PG/MSSQL timestamp domains. Shared plan produces
  precisely the same normalized 17 service payloads across backends;
  immutable source, exact promoted rows and stage consumption, unchanged
  unrelated Params/Files, schema/created tables/seed rows identical to
  control, no remaining stage, explicit first-plan repeat refusal and
  source drift/malformed module refusal. SQL clocks only: not live SQL
  writes, executor transaction receipts or fresh native parity.

| Targeted command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::own_file_first_commands_xml_cf_on_both_profiles -- --exact` | intended RED (00b98f888); GREEN 1/1 (15.16 s) |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap commands:: -- --nocapture` | 2/2 |
| `cargo test --locked -p ibcmd-config-apply --test first_publication first_publication_commands_exact_portable_backend_plans -- --exact` | 1/1 |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | valid before code and final |
| `tools/validate-physical-adapter-policy.ps1` and `-SelfTest` | passed; exact union of prior 379 baseline records plus 2 new production paths, each empty occurrences, no changes to old allowance |

## Affected gate

`cargo xtask check --base fbe516672225d39496388e39a0971ad45b4dff7d --keep-going`
on the exact code head: **9/9 steps PASS**.
The two earlier 8/9 attempts both passed every test step. Clippy could not
compile unrelated test targets because the selectively copied public pin
omitted compile-only `Rights.xml` and then `pixel.png` (failure log
hashes `00cccd6a122ffc2bdfaeaa5000d60efe98db57d0cfaafc40e82bbe7689543f2e` and
`80731e6228f0c08962e79fb524a330280e64ef54268b99baf951fa64d17f71a1`). A multiline include-macro census
found exactly these two external compile fixtures; both source and copied
content were checked against the exact pin. With no code changes, the final
gate passed strict workspace-crate all-target Clippy, format, root package
compile check, the affected crate tests and all **47** File integration
tests. Existing opt-in live SQL tests were ignored, not run.
Full `cargo xtask ci`, hosted checks, independent grouped review and live
SQL acceptance are separate integration gates.

Final log receipts (SHA-256; logs not retained after owned target cleanup):

| Step | Passed / ignored | SHA-256 |
| --- | --- | --- |
| check-root-package.log | pass | `847ee43e1249b945d63fe30e945a9822ca4484156850ad4ba16754b1ca3f6af6` |
| clippy-workspace-crates.log | pass | `34040f277bb61eb0b0827b04c456f852e964035ba54470c04b1a2fc0acde3c3f` |
| format.log | pass | `a0722d0aee233203a4651decd38d31375956f1a06582baf677a1f3d844de25ae` |
| test-p-ibcmd-config-apply.log | 316 / 2 | `df7d5d42fc8d499b027c512de62ea032a363b0735f13aeace932593709e0ec3c` |
| test-p-ibcmd-metadata-model.log | 95 / 0 | `f42465b5481942513e3e8591a31cf87ee6bfbd1f6e02c1c3da2d89bbadd86120` |
| test-p-ibcmd-restructure-engine.log | 222 / 3 | `1ec8fb57ed0981312d462ea86beccdf1ff899b7812ba06cbe91c54a9caa99b35` |
| test-p-ibcmd-restructure.log | 70 / 0 | `434d5b731b89f63f20c0c9c8e1e39f24fbdc3c75fabfdaf5dad17d7ab750a258` |
| test-p-ibcmd-schema.log | 137 / 0 | `c0c0c1c504c94a1f7d2a11b70e358f0de4d04d9d995b6287fc0a2058a8962385` |
| test-test-integration-file-infobase.log | 47 / 0 | `adc493fab6131534bd5e549eac86cae74f2a570f069fae687f342b2ace1048e5` |

## Resource custody

Owned unique worktree `F:\ibcmd-901-initial-commands`; its own target,
temporary roots and tiny public fixture subsets only. Jobs=3, offline
locked; debug=0. The actual File tests' Drop guards removed generated
source trees, disposable 1CDs, backups, CF, export/settings immediately
on return. No residual databases or exports, no SQL session, native
executable or shared build cache. Temporary paths and the copied
`tests/fixtures/1c-fixtures/coverage` subtree were verified absent after
each run. Target retained only for the immediately following planned
verification step. The fixture subset was never a full submodule copy;
source and destination hashes verified against the pin. Machine-wide
free-space counters include concurrent agent activity, not attributable
solely to these removals.

| Owned cycle (relative to worktree) | Removed; verified absent | Free C before → after cleanup (bytes) | Free F before → after cleanup (bytes) |
| --- | --- | ---: | ---: |
| agent-tmp-spec-red | empty temporary root | 30,592,036,864 → 30,591,672,320 | 254,074,306,560 → 254,322,601,984 |
| agent-tmp-red | empty scratch; 10 XML / 25,513 B | 30,075,195,392 → 30,075,195,392 | 249,636,597,760 → 249,636,655,104 |
| agent-tmp-green (test compilation failed: test-only imports) | empty scratch; 10 XML / 25,513 B | 30,097,833,984 → 30,098,907,136 | 247,710,306,304 → 247,716,130,816 |
| agent-tmp-green-2 (three targeted commands) | empty scratch; 50 XML / 84,153 B | 30,105,243,648 → 30,105,243,648 | 244,922,318,848 → 244,922,556,416 |
| agent-tmp-spec-final | empty temporary root | 30,036,647,936 → 30,110,732,288 | 244,239,765,504 → 244,119,044,096 |
| agent-tmp-xtask (first) | empty scratch; 156 XML / 474,634 B | 30,096,166,912 → 30,096,166,912 | 237,194,264,576 → 237,194,424,320 |
| agent-tmp-xtask-final (second) | empty scratch; 157 XML / 475,966 B | 30,102,286,336 → 30,102,351,872 | 231,726,641,152 → 231,726,473,216 |
| agent-tmp-policy (self-test) | empty temporary root | 30,098,534,400 → 30,096,797,696 | 236,330,991,616 → 234,294,468,608 |
| agent-tmp-xtask-complete (9/9) | empty scratch; 157 XML + 1 PNG / 476,036 B | 30,103,158,784 → 30,103,224,320 | 222,791,184,384 → 222,792,159,232 |
| target | 30,119 files / 12,858,137,285 B; no matching active build/test process or reparse points | 30,099,537,920 → 30,096,654,336 | 222,731,902,976 → 234,770,989,056 |

Before each build the F free-space reserve was at least 50 GB, C at
least 20 GB; final worktree removal follows this evidence commit.
No temporary DB, export, source subset, settings or target retained.
Only Git commits/evidence are handed off.
