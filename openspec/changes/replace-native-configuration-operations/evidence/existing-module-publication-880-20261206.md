# Existing ordinary module publication — #880, 2026-12-06

Base `e35a6c63d9cdb71476e18b3a214346bf57c807eb` is the already reviewed
integrated first-executor and protected PostgreSQL reader foundation.
Recovered the narrow shared planner and adapter judgment from `d3bee861c`
(File) and `9cd11caab` (PostgreSQL), retaining the stronger current
complete-DEFLATE module validation, source profile selection, held locks,
selective DML, exact command receipts and forward-only recovery artifact.
No broader historical descriptor, structural, extension, registration or
inverse executor was reintroduced.

Historical evidence, not a fresh run here:

- `d3bee861c:openspec/changes/replace-native-configuration-operations/evidence/file-existing-body-publication.md`
  records 598 component tests, 24 File CLI tests and six private
  platform-free candidate cycles on both profiles.
- `9cd11caab:openspec/changes/replace-native-configuration-operations/evidence/postgres-existing-publication.md`
  records live SQL cycles on both historical profiles, exact staged headers,
  real write/disconnect rollback, and a broader historical inverse. Those
  live measurements do not certify the current candidate.
- `0c34c7834` fixes broader Source-accounted import and template/module
  overlay cases. The compact fresh-own-export edit in this increment
  imports normally on both profiles without that larger importer graft.
  No claim is made about the broader retained source corpus.

## Failing-first

The exact File CLI test in `2c4ae5a1c6692d1a2fa4f98b63db55fff4676aeb`
created an own 8.3.27 database, imported its clean source, performed the
first own apply, exported, edited a module in the fresh export and
imported with normal verification. Existing apply then failed at the
expected first-only admission:

```text
File first publication requires an empty active configuration; an existing-configuration change is not admitted
```

Command `cargo test --locked --offline -p ibcmd-rs --test integration
file_infobase::own_file_existing_module_apply_on_both_exact_profiles
--no-default-features -- --nocapture`: RED 0 passed, 1 failed; all owned
database files removed. The final regression succeeds for both exact
8.3.27.2214 and 8.5.1.1529 using the same own commands and an empty PATH.

## Boundary and admission

- The pure shared planner binds the complete physical configuration
  fingerprint separately from the backend's held context. It checks
  strict complete versions/root/version/descriptor framing, exact
  unchanged descriptor bytes after inflate, same metadata/asset census,
  mandatory owner, actual physical parts, new non-nil module version
  identity, and no unresolved dynamic/unfinished/removal state. The
  ordinary exact-count snapshot contract is inherited from the current
  base; native database count-lag support is separate acceptance work.
- Existing `ibcmd-apply-check` resolves the owner and suffix. Its storage
  provider receives a copy-ready callback (default unchanged for other
  routes). Only changes classified by the typed `SourceAssetRegistry`
  as `Module` and carrying ordinary validated text are admitted. No
  protected or opaque text is interpreted or regenerated. A changed body
  outside those typed routes refuses even if the general check calls it
  structurally safe. Unchanged unrelated records remain untouched.
- Read actual main/extension DBNames entries under the held snapshot;
  the shared `names_tables::kind_names(ExchangePlan)` mapping supplies
  the `Node` storage role. Check the actual registration record counts.
  Any registration work refuses. Ordinary active/pending extension
  state stays outside this increment; existing first guards remain in
  force, without modifying rights, licensing, access or instance state.
- File publishes Config/ConfigSave and the changed mobile ring in one
  existing verified descriptor-bound writer; unchanged Params and schema
  tables are excluded from the mutation list. The exact original file
  is the single backup. A semantic fingerprint does not permit rebinding
  a stale backend context to a different full physical file.
- PostgreSQL uses the existing complete public-relation transaction and
  exact canonical core layout, preserved table definition/data digest,
  actual database identity and target profile. Recheck those and the
  complete source before writing; preserve selectively unchanged physical
  rows; verify the complete planned postimage and retained tables before
  commit. A dedicated forward-preimage manifest includes the physical
  binding. The existing first-preimage schema/format stays unchanged,
  and no automatic inverse is added.

## Actual File verification

The clean compact source (Language and CommonModule) and an indexed
unrelated numeric/binary sentinel are used on both exact profiles. The
test asserts the complete staged/active XML trees including
ConfigDumpInfo.xml are byte-identical after applying, the edited BSL
contains the intended new statement, every promoted staged record has its
exact headers, all other active records remain intact, Params, DBSchema,
SchemaStorage and non-mobile Files are identical, mobile ring advances,
sentinel rows and indexes remain valid, the original file is the backup,
and the next empty-stage apply leaves file and backup byte-identical.
Every import has normal verification and each subcommand uses own binary
only. This is an actual own File lifecycle, not a new native comparison.

Separate File snapshot controls refuse a stale full backend context with
unchanged semantic fingerprint, actual DBNames Node allocation, malformed
module payload, unclassified stage row, descriptor change, unresolved
extension state, unfinished `.new`, dynamic Params alias, nonempty
removal marker, missing active body, and unchanged module version identity.
Each refusal retains exact full-file bytes and prior backup. An initial
synthetic dynamic alias setup exceeded the File writer's checked native
index name width; shortened the inert alias without changing production
code so the intended apply guard is reached.

## Synthetic PostgreSQL verification

The protocol test compiles each compact source profile, derives its first
plan, stages a single ordinary module edit and a new generation/version
map, then serves that complete snapshot through an owned loopback mock.
No real server or credential is used. The test runs both profiles' full
module publication and empty-stage repeat; verifies the exact relation
lockset (including a case-distinct unrelated control), exact selected
DELETE and COPY mutations, all staged and retained row bytes/headers,
unchanged Params/schema/non-mobile Files, mobile ring, immutable forward
artifact and the checked no-op. No DDL or schema/service updates occur.

The synthetic failure controls preserve the complete durable preimage on
registration work, wrong DELETE receipt, wrong COPY receipt, changed
retained-row postimage, and a rollback receipt for a requested COMMIT.
A complete rehearsal rolls back and removes its unused recovery artifact;
the failed COMMIT attempt retains the sealed immutable preimage evidence.
No post-commit restoration is attempted. These are genuine wire-protocol
checks of the own executor but not new live PostgreSQL measurements.

## Fixture custody and policy

Only five small pinned submodule fragments were copied temporarily for
existing compile-time and first-publication tests (the exact pin
`e059932b527bc6e7e3f33916a30c225039076588`): one 1,332-byte role-order
fixture and four `CovTemplate.xml` descriptors (4,490, 4,216, 4,545 and
4,271 bytes). Source Git blob identities were verified against the pin;
each file copy's bytes were independently compared. No submodule change,
fixture rewrite or full fixture clone was made.

The physical-adapter policy registry adds exactly three new production
paths with **empty** occurrence lists (`portable/change.rs`,
`portable/check.rs`, `postgres_apply/context.rs`); all 353 prior records
remain semantically identical. No added occurrence allowances. The
shared protocol constants and derived-cache schema role are reused.

## Verification receipt

Code `fc050b955e4480f78222415787f94443209ad023` (tree
`ab238103e1e5a944240234400ba4b7eaaf2bec5d`), with the earlier RED above:

| Check | Result |
| --- | --- |
| `cargo test -p ibcmd-apply-check --lib` | 129 passed, six existing opt-in cases ignored |
| `cargo test -p ibcmd-restructure --lib` | 56 passed |
| `cargo test -p ibcmd-config-apply --lib` | 229 passed |
| `cargo test -p ibcmd-config-apply --test file_snapshot` | 18 passed (including ten refusal variants and stale context) |
| `cargo test -p ibcmd-config-apply --test first_publication` | 4 passed |
| `cargo test -p ibcmd-config-apply --test postgres_existing_protocol` | 1 passed, eight synthetic scenarios |
| `cargo test -p ibcmd-config-apply --test postgres_snapshot_protocol` | 21 passed |
| `cargo test -p ibcmd-rs --test integration file_infobase:: --no-default-features` | 28 passed |
| `cargo clippy -p ibcmd-config-apply -p ibcmd-restructure -p ibcmd-apply-check --all-targets --no-deps -- -D warnings` | passed |

All test/Clippy commands use `--locked --offline`; the component and
root suites affected by the final equivalent lint-only let-chain change
were rerun on the exact code. Total 486 tests passed, six existing opt-in
cases ignored. The root and integration warning counts (13 and 49)
matched the RED merge-base build. Scoped rustfmt, physical policy guard
with its self-test, pinned strict OpenSpec 1.6.0 validation and staged
diff whitespace checks passed. Workspace-wide integration gates are
separate from this bounded increment.

## Cleanup ledger

No native process, live database or external credentials were used.
The temporary File DBs, exact backup copies, exported source trees,
synthetic SQL artifacts and loopback endpoints were owned by the individual
test guards and removed after their cycles, including refusal and repeat.
The RED, first GREEN, protocol, failed setup and final verification roots
were checked to contain zero files; their empty directories were removed
and verified absent. The strict validation produced only a 1,472,592-byte
Node compile cache in the owned gate root. Direct recursive emptying of
this cache was blocked by policy and was not bypassed. The final audit
of the owned target confirmed no reparse points, no active process and
no temporary data except that small cache and empty directories.

`cargo clean --target-dir` removed the exact owned build target
`F:/ibcmd-880-existing-module-apply-target`: 22,148 files, 7.6 GiB, with
the target and all its temporary roots verified absent. F: free space
was 245,129,420,800 bytes immediately before and 252,413,337,600 after
cleanup (other agents run concurrently). No large artifact is retained;
the compact code, tests and evidence remain in the branch. The broader
Source-accounted, count-lag, structural/registry and live PostgreSQL
acceptance is not declared complete by #880.
