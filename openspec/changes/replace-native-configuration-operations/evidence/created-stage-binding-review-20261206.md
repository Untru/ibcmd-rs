# Generation receipt and combined creation stage binding — 2026-12-06

Correction base: `631062d146ca8e813f2a45d82aba539918bea573` (#875, #879).

## What is bound

- The MSSQL generation reader captures `@@TRANCOUNT` and `XACT_STATE()` in
  `DECLARE` before selecting their values. This uses the existing measured
  SQL Server 17.0.1155.3 behavior, not a new live measurement: the historical
  record at `8819be801:docs/apply/evidence/mssql-seeded-physical-recovery.md`
  documents an autocommit SELECT observing `(0,1)` (transaction count,
  XACT state) and confirms the caller-state capture via DECLARE. The synthetic
  generation session now models that distinction, including idle reads before
  BEGIN and after ROLLBACK.
- Combined creation carries the in-process staging receipt computed from the
  exact parts supplied to each writer, through the creation's own import/load
  result. Names, part numbers, attributes, declared lengths, part bytes and
  count are framed and hashed in a deterministic order. The writer-assigned
  timestamps and all other physical inputs remain bound by the executor's
  existing full snapshot guard. No unbound post-stage read supplies the
  expected receipt. SQL Server derives it from the same base-free bulk parts;
  PostgreSQL and File use their common stage plan. This does not implement an
  existing-generation planner or change CF transport admission/commit logic.
- The File writer's retained descriptor, PostgreSQL's locked snapshot and
  MSSQL's first-publication plan (rechecked under the existing transaction
  guards) must match that receipt with empty active configuration. Lost or
  substituted preparation (even under the same generation UUID) refuses
  before apply writes; a source-bearing combined operation cannot claim a
  no-op as successful application. An intentionally blank File creation still
  confirms an empty stage as a no-op. Standalone apply keeps its old contract.

## Verification

Rust 1.95.0, Windows, `--locked --offline`, three cargo jobs, debug symbols
disabled. No native platform or actual SQL server was contacted. SQL cases
are synthetic clients or an in-process PostgreSQL protocol peer.

- RED: `cargo test --locked --offline -p ibcmd-rs --lib dropin::
  --no-default-features -- --test-threads=1` — 83 passed, two intended
  failures. After clearing an actual File preparation on 8.3.27.2214, the
  original combined route returned `ok: true`, `nothing_to_apply: true`,
  `generation: null`; the measured idle-state simulation rejected the old
  generation reader with `MSSQL generation read transaction is not in its
  expected state`.
- Same command GREEN, including a final rerun — 86/86. Actual compact File
  import on both 8.3.27.2214 and 8.5.1.1529: the unchanged stage publishes;
  a cleared stage, same-generation changed attribute, and same-generation
  re-encoded packed row refuse with the expected stage mismatch, preserving
  byte-for-byte the data file and its prior backup. Blank File no-op remains
  successful and unmodified. The MSSQL receipt test now requires the
  DECLARE capture and subsequent SELECT of captured state.
- `cargo test --locked --offline -p ibcmd-config-apply --lib first_route_tests
  -- --test-threads=1` — 4/4, including both profile plans given their own
  stage receipt and refusal of cleared/substituted stages or nonempty active
  storage.
- `cargo test --locked --offline -p ibcmd-config-apply --test
  postgres_snapshot_protocol --test snapshot -- --test-threads=1` — 22/22
  protocol and 14/14 snapshot. A missing/substituted stage triggers rollback
  before publication; a matching receipt reaches the preexisting named-profile
  admission. Multipart identity covers names, numbers, lengths, attributes,
  bytes, count and duplicate keys, independently of read order and clocks.
- `cargo test --locked --offline -p ibcmd-rs --test integration file_infobase::
  --no-default-features -- --test-threads=1` — 33/33, inclusive of structural
  `create --import/--load --apply` on both represented File profiles and
  retention of a successfully prepared but unapplicable stage.
- `cargo xtask affected --base 631062d146ca8e813f2a45d82aba539918bea573`
  identifies ibcmd-config-apply, root coverage and the final CI requirement.
  `cargo xtask check --base 631062d146ca8e813f2a45d82aba539918bea573` — first
  attempt lacked the pinned submodule's compile-time Rights.xml input;
  after providing exact pinned blobs in the disposable worktree, 4/4 steps
  passed (format, workspace-crates strict Clippy, root all-target check,
  ibcmd-config-apply suite: 294 passed, two existing opt-in live PG tests
  ignored). Final `cargo fmt --all --check`, `git diff --check`, physical
  adapter policy guard and offline OpenSpec 1.6.0 `validate
  replace-native-configuration-operations --strict --no-interactive` passed.
  No baseline allowance was changed.

Full integrated CI and live SQL acceptance remain outstanding. Synthetic
protocol/planner tests do not certify a new server-side execution result.

## Resource ledger

All mutable test resources were under the owned unique worktree
`F:/ibcmd-879-expected-stage-review-fix`; each isolated `agent-tmp-*` root
was absent after that run's cleanup. Disposable File bases/backups used
test-owned unique UUID children, released by Drop; no preserved DB/dump
artifact remains. The ledger records the free bytes on C:/F: immediately
before the run and after removal (RED initial/cleanup measurement was rounded
GiB). Concurrent unrelated jobs may change free space. Temporary root sizes
at cleanup were zero; File CLI left one empty `ibcmd-rs` child, also removed.

| Owned relative path | Removed bytes | Free before C:/F: | Free after C:/F: |
|---|---:|---|---|
| `agent-tmp-red` | 0 | 32.15/234.98 GiB | 32.14/231.66 GiB |
| `agent-tmp-green` | 0 | 32.14/229.53 GiB | 34508587008/244469645312 |
| `agent-tmp-mssql` | 0 | 34507550720/244350496768 | 34498473984/242268909568 |
| `agent-tmp-postgres` | 0 | 34498142208/242268905472 | 34498953216/242134409216 |
| `agent-tmp-file-cli`, four pinned files | 17522 | 34491879424/242134376448 | 34490388480/241230602240 |
| `agent-tmp-affected` | 0 | 34489208832/241127112704 | 34411970560/244165337088 |
| `agent-tmp-check` (missing input) | 0 | 34485735424/244172316672 | 34486312960/242326573056 |
| `agent-tmp-check-retry`, five pinned files | 18854 | 34483298304/242196684800 | 34439925760/242895409152 |
| `agent-tmp-final-root` | 0 | 34435223552/242977615872 | 34471862272/242898694144 |
| `target` | 9951395494 | 34434203648/242754957312 | 34470559744/251958603776 |

The temporary fixture copies were confined to `tests/fixtures/1c-fixtures/coverage`:
four `CovTemplate.xml` descriptors of the represented platforms and the
one `8.3.27.2214/corpus-native-right-order/native/Roles/CovNativeRightsOrder/Ext/Rights.xml`
for the strict crate check. Every raw Git blob matched pinned submodule
`e059932b527bc6e7e3f33916a30c225039076588`; the four-file group and five-file
group were removed after their respective runs. A first 4545-byte copy was
removed immediately after discovering the parent repository's hash filter
was inappropriate; the raw immutable blob check was used for both successful
copies. No fixture changes were committed. The owned target was retained
only for subsequent checks and `cargo clean --target-dir` removed its 20,571
files at completion, after reconfirming the exact path, no owned process and
no reparse points. Its absence and the absence of all temporary roots were
verified. The retained artifacts are only source, tests and this compact
evidence in the corrective branch.
