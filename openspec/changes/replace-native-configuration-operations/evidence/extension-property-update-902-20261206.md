# Settled local extension property update (#902), 2026-12-06

Integrated predecessor `b44d5569e75767212a6b4678f2bbe73f2244aa9c`;
frozen failing witness/spec `544fdfdf4906534e9d8ecdcf1f44adae5139b166`;
identical measured #903 prerequisite `5125375d5e87355d29a1439e293a888a95f0ce78`
(cherry-pick of `c2dc762daf10c4123d8480efc0d7c15be187a68c`);
exact #902 code `6421cb88b95f7642b56b26cbd11d61eafe97a28d`.
Rust/Cargo 1.95.0, public fixture pin
`e059932b527bc6e7e3f33916a30c225039076588`. No new dependencies, vendor
edits, native executable or live SQL operation.

## Historical measurement, current bounded route

Historical components `1946913cf`, `77159be8665bf287762fa0478a51a01da2f16f4e`,
`a9b1c819f` and `4cb0c4806` establish the property encoding and prior
physical epoch. Native File aggregate SHA-256
`f2e02fbf8cd0eb64c76bd20dbdf758affbc736ad3d541d4daa2d44784cc7a1eb`.
Historical candidate read-only snapshot replay source `d85d1d872bc5dc451fe8b2f68ede51ed52b99608`,
binary `309f44bb508006a820524ab545376f474719f11fa26f03b4a1dbe90a678239fb`,
run index `ed9fa8ac7f903dee35cebfdd1f648c68df0d788e635d1a261f5484713edfaa9c`,
matched all twelve frozen File property transitions, all 70 table-row
hashes, native records-object epoch and exact preimage backups. These
historical receipts are not new native or live SQL execution of this
candidate. The historical SQL controls are post-update snapshots; the
`4cb0c4806` PostgreSQL harness is separately opt-in, not transplanted or
run against a live service here.

The explicitly requested active, safe-mode, unsafe-action-protection,
security-profile-name and distributed-use property changes affect only
the selected local registry row. The counted profile has measured ASCII
byte-count and UTF-16LE code-unit-count grammar; empty profile is the
existing empty marker. Nonselected encoded bytes, metadata and version,
opaque trailer fields and active CAS digest are kept. The prior stamp
comes from the actual prior File native current pair, positive integer
PostgreSQL version or 8-byte MSSQL engine rowversion. Same values and
`scope=infobase` are own no-ops; explicit profile-clear and native repeat
epochs are not claimed new native parity controls. Data-separation scope,
ambiguous identity/name/order, unknown profile, invalid epoch and
unclassified/pending generation refuse. No automatic privilege/scope
change, remote/manage/authenticated route, configuration publication,
extension installation or deletion is admitted.

The existing bounded compatibility publication decoder is unchanged;
only the active registry property transition uses the display envelope
grammar. The established #891 same-snapshot active CAS path and settled
schema/marker checks are shared. Selected complete part census and
SHA-1 identities, manifest format, and complete raw-DEFLATE framing are
validated before mutation. Neither distributed flag admission nor
profile decoding is extended to unrelated publication/export routes.

File keeps the full ordinary writer index/layout verification. The
candidate copy verifies exact typed selected/unselected raw registry
rows, index and records-object counter before replacement, and protects
all non-target table pages, original snapshot and backup. Initial native
fixture test refused solely on an unrelated long FILES key (56 UTF-16
characters, old admitted range 1..43); the identical #903 measured
secondary-run encoder resolves it. No skipped index verification or
broadened fallback path was introduced.

PostgreSQL binds ordinary relation identities before and after acquiring
exclusive NOWAIT locks, checks complete SELECT/UPDATE/transaction command
receipts and immutable transaction marker, rejects registry triggers/rules
and checks the whole typed registry postimage before COMMIT. A lost marker,
unconfirmed rollback or COMMIT acknowledgement cannot claim a confirmed
unchanged state. MSSQL uses the dedicated guarded precommit transaction,
full unfiltered/unmasked catalog identity and relation counts, exclusive
registry lock, measured column layouts, no enabled registry triggers/FK
or indexed view, parameterized selected ID + previous rowversion, actual
engine returned rowversion and full registry postimage; date offset is
bound in the same session. Final cancellation check is inside the shared
transaction owner immediately before COMMIT. No other relation is written;
no claim about unrelated concurrent application writes or a global engine
rowversion allocation during rollback.

## Real checks

- On the frozen RED exact source the six-transition measured witness
  failed as intended, `native update 0 did not change` (1 failed, no
  compilation error). GREEN compares all six exact normalized envelopes.
  Epoch, noncanonical-but-valid unselected UTF16 profile preservation,
  old publication-decoder refusal, malformed/truncated body, unknown/nil
  identity, stale/zero/overflowing epoch and invalid profile are permanent
  unit controls.
- Fresh own File 8.3.27.2214 and 8.5.1.1529 bases created/imported/applied
  by candidate; compact test-only physical registry/CAS seed with two
  separately named images and an unrelated indexed row. Twelve actual
  CLI transitions (six per profile) compare independently frozen raw
  envelope bytes after substituting only digest and actual prior stamp.
  Every transition checks real records-object counter +1, selected current
  version, preserved creation version, unchanged full other-table row
  census and unselected registry row, exact prior 1CD backup, and repeat
  byte-no-op. Wrong expected private-candidate epoch, unknown/exact-case
  name, data-separation scope, duplicate flag, invalid profile, dialect
  mismatch and pending ConfigSave refuse with both file and backup
  unchanged. Scope-only no-op preserves the already changed file.
- Own update of the retained native applied 8.3 File snapshot also passes
  after the exact #903 key prerequisite. The selected local flags/profile
  change, info reads the counted Cyrillic profile, CAS digest and all
  other rows are preserved. Two actual File tests GREEN (9.21s).
- Root 71 covering unit tests pass, including current read-only
  extension/capture/inventory/parser/help regressions. PostgreSQL uses
  actual simple-query wire requests to a loopback fixture, 10 scenarios
  including success and lost-transaction, plus no-op on each profile;
  catalog/lock drift, pending, trigger, malformed CAS, short UPDATE,
  unselected postimage drift, missing COMMIT receipt and lost transaction
  never produce success. Rollback acknowledgements and immutable synthetic
  postimages checked. MSSQL uses a synthetic dedicated transaction callback
  with exact parameterized UPDATE and transaction/catalog/row/census
  receipts, nine scenarios including success plus no-op on each profile;
  errors restore fixture preimage in the synthetic owner, unconfirmed
  COMMIT is not called a rollback. This is not live SQL or TDS server
  execution. Strict SQL crate tests cover shared transaction guards.
- Before the measured #903 prerequisite the full selected root integration
  suite had 36 pass, 1 fail solely on that native FILES input; the compact
  both-profile tests and all 71 units had passed. After the prerequisite
  both actual File tests and all 71 units pass on the exact #902 code.

| Targeted command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features mssql_extensions::update::tests::native_file_flags_and_counted_profiles_are_exact_on_both_profiles -- --exact` | RED at 544fdfdf; GREEN exact measured transition |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features -- mssql_extensions dropin::extension_update dropin::extension_save dropin::extension_query dropin::generation_id dropin::parse dropin::help --test-threads=1` | 71 pass |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_extension_export::own_extension -- --test-threads=1` | 2 pass |
| strict OpenSpec `replace-native-configuration-operations` (pinned 1.6.0) | Valid |
| physical-adapter guard and self-test | Pass, exact old 379 records plus one new empty-path record |

Full grouped CI/independent review and authorized live PostgreSQL/MSSQL
replay remain integration acceptance, not claimed by this component.

## Exact affected gate

`cargo xtask check --base b44d5569e75767212a6b4678f2bbe73f2244aa9c --keep-going`
on `6421cb88b95f7642b56b26cbd11d61eafe97a28d`: **8/8 PASS**.
Strict all-target workspace-crate Clippy, format, root compile check,
affected crate tests and the full selected root File extension/CLI
integration suites passed. The two opt-in tests stayed ignored:
retained native V76/V68 configuration interface pairs and the live
PostgreSQL storage test. No native CLI or live SQL. The root's existing
compile warnings were not expanded by these changes. Full grouped CI
remains a separate integration acceptance step.

| Step | Passed / ignored | SHA-256 |
| --- | --- | --- |
| check-root-package.log | pass | `22eb7b34f4c2277e2e80b428ab26afdd5bc57e6410f7839ff95fcc95982b9e9d` |
| clippy-workspace-crates.log | pass | `c19e313a5c93353c257da8b31b7df800fcfb97d4d6708002d378a34ea2728b76` |
| format.log | pass | `a0722d0aee233203a4651decd38d31375956f1a06582baf677a1f3d844de25ae` |
| test-p-ibcmd-dump.log | 1411 / 1 | `ad93b8e0eecc699eb8f58342cff1961753f42def70ef343ba5821889997029b4` |
| test-p-ibcmd-filedb.log | 75 / 0 | `181247c2b227ff82bb4bcced27576fcfd034b5ba0ad0142bf9541570bd7e4c92` |
| test-p-ibcmd-schema.log | 137 / 0 | `84de00dad923f9fb91f86fe9605ffd4ef3c43a22080fd529cf153a1cdd2172d7` |
| test-p-ibcmd-sql.log | 46 / 1 | `13bf430db0d35fee9768f944cc0d281739a76bb79c884ad7e485571664598881` |
| test-test-integration-dropin-cli-file-extension-export.log | 37 / 0 | `cede609545a84e678914d0c800317cacbc2651dd35dfb019d2bc4a0f74da6882` |

## Resource custody

The only owned checkout was `F:\ibcmd-902-extension-update`, and its own
target and per-run temporary roots. Cargo jobs=3, debug=0, locked/offline.
F reserve 50 GB, C reserve 20 GB checked before build; actual F/C free
space above that reserve throughout. File test Drop guards removed all
disposable infobases, backup and temporary files/exports. Loopback
fixtures closed their sockets and joined their worker threads; no DBMS
server connection or real SQL database created. These roots were empty
when their command completed and immediately removed with path and
reparse-point checks. The affected gate copied five XML and one PNG
(6 files / 9,162 B) from the public pinned source, source and destination
hash checked individually; not a full submodule copy. Only the owned
build cache was retained while the immediately following planned test
needed it. Machine-wide free counters include other agents' activity.

| Owned cycle (relative to worktree) | Removed; verified absent | Free C before → after cleanup (bytes) | Free F before → after cleanup (bytes) |
| --- | --- | ---: | ---: |
| agent-tmp-red | empty scratch | 29,851,926,528 → 29,851,926,528 | 248,497,950,720 → 248,497,950,720 |
| agent-tmp-green-1 | empty scratch | 28,921,331,712 → 28,921,331,712 | 243,602,272,256 → 243,602,272,256 |
| agent-tmp-file-green | empty scratch | 28,682,383,360 → 28,682,448,896 | 242,355,392,512 → 242,355,392,512 |
| agent-tmp-unit-green | empty scratch | 28,440,977,408 → 28,440,977,408 | 242,389,225,472 → 242,389,225,472 |
| agent-tmp-policy | empty policy/self-test scratch | 28,202,409,984 → 28,202,409,984 | 242,404,564,992 → 242,404,605,952 |
| agent-tmp-spec | empty spec scratch | 28,216,745,984 → 28,216,745,984 | 242,404,200,448 → 242,404,265,984 |
| agent-tmp-final-targeted (native fixture refused long FILES key) | empty scratch | 27,932,909,568 → 27,932,897,280 | 241,758,011,392 → 241,752,682,496 |
| agent-tmp-prerequisite (both actual File tests GREEN) | empty scratch | 27,738,083,328 → 27,738,083,328 | 241,515,900,928 → 241,515,900,928 |
| agent-tmp-spec-final | empty spec scratch | 27,499,937,792 → 27,499,937,792 | 240,892,928,000 → 240,892,665,856 |
| agent-tmp-policy-final | empty policy scratch | 27,504,324,608 → 27,504,324,608 | 240,220,102,656 → 240,218,988,544 |
| agent-tmp-xtask + tests/fixtures/1c-fixtures/coverage | empty scratch; 6 pin-verified files / 9,162 B | 27,230,183,424 → 27,230,183,424 | 235,249,668,096 → 235,249,692,672 |
| target | 27,441 files / 12,838,637,657 B; no owned active build/test process or reparse-point | 27,225,849,856 → 27,195,510,784 | 235,345,068,032 → 247,225,438,208 |

The target was removed by `cargo clean --target-dir` and verified absent.
The clean owned worktree is removed immediately after this evidence is
committed, with exact branch retention verified. Only Git objects and
this compact receipt remain; no temporary database, CFE export, source
subset, build cache or diagnostic scratch is handed off.
