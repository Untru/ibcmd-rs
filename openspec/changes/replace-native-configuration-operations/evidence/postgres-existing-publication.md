# PostgreSQL existing module publication

## Scope and implementation

PostgreSQL now executes the shared portable existing-publication plan for
same-inventory module-body changes. It does not reuse first-configuration
bootstrap and does not translate MSSQL SQL. Source and staged row/part
headers, mobile-version mutations and admission remain owned by the shared
planner. The CLI prints the shared plan warnings.

The adapter reads real main and extension DBNames books and actual canonical
registration-table record counts under its complete initial lock set. The
verified context binds the source/root fingerprint, selected platform profile,
actual server/database identity, exact relation inventory, all six core table
definitions, and complete non-core definitions/data digests. Case-distinct
physical identifiers remain distinct throughout locks and preservation.

Recovery format v2 retains these physical facts with exact preimages before
publication. It verifies their binding and the complete committed postimage
before restoration. Legacy v1 first-publication artifacts remain readable;
a v1 artifact describing an existing publication is rejected. A changed
physical definition or application record prevents recovery before writes.

## Failing-first and actual CLI evidence

The existing candidate first refused the applied-42/staged-43 synthetic
fixture with the first-publication-only admission error. The spec was written
before routing this branch through shared `plan_change`.

All final candidate calls used an empty PATH. No native process or new native
oracle participated. Sources are owned disposable synthetic clones; retained
save/oracle references remain unchanged.

| Profile | Actual cycle | Compared files | Missing / extra / changed |
| --- | --- | ---: | --- |
| 8.3.27.2214 | save CF → load → apply 42→43 → XML → save CF → XML → repeat | 8 | 0 / 0 / 0 |
| 8.5.1.1150 | save CF → load → apply 42→43 → XML → save CF → XML → repeat | 8 | 0 / 0 / 0 |

Every file, including ConfigDumpInfo.xml, is compared by SHA-256. The module
contains 43 after publication. The report identifies `postgres-own-change-apply`,
creates zero application tables, and repeat reports a checked no-op.

## Backend failure and recovery evidence

Both profiles passed the actual opt-in existing-publication test:

- Rehearsal retains exact source rows and both case-distinct control records.
- A concurrent writer of the uppercase control table blocks apply.
- Genuine Node allocations in either main or extension DBNames, and an actual
  canonical registration-table record, refuse publication without changing
  configuration. The registration-row witness is clean-room test data, not a
  claim of native registration-format parity.
- A real server CHECK constraint fails the Params write after Config writes;
  the transaction retains every original row/header and control record.
- Applied rows preserve exact complete staged bytes and headers; Params and
  schema are unchanged and the shared mobile-version ring is published.
- Changed core constraints or application/control data prevent restoration.
- A real protocol relay forwards traffic unchanged, then disconnects only the
  owned recovery connection immediately before ConfigSave COPY. Config has
  already been restored in the server transaction; disconnect rolls it back
  to the full applied postimage. Final recovery restores exact original data.

The four existing first-publication cases were rerun under v2: both profiles
with zero tables and with three application tables. They additionally cover
corrupt recovery packs and refusal to drop new application data. The same
real mid-recovery disconnect proves rollback after created-table DROP and
Config restoration. All four restore exact original snapshots afterward.

## Verification and remaining scope

- `cargo test --locked -p ibcmd-config-apply`: 260 passed, four opt-in backend
  tests ignored in the ordinary run; six selected live cases passed separately.
- `cargo xtask check`: 19 steps passed, including affected crates and both
  selected root integration suites. The initial missing-fixture failure was
  resolved by initializing the exact pinned submodule; no source workaround.
- Config-apply clippy, all targets with `-D warnings`: passed.
- Root binary build with locked dependencies and no default features: passed.
- Physical-adapter policy and OpenSpec strict checks: passed. Only the reviewed
  v1/v2 recovery-protocol identifiers and an empty context-module registration
  were added; every prior baseline occurrence was retained.

Candidate binary SHA-256:
`51ab3be52c4de06377898f26bd3fb892009c737f2f225a75b97cf683bef95c4a`.
Immutable private manifest SHA-256:
`9b268cd2f607e7401fe3edc469bdd391edc1a3fe7ea15bbea23c2d20e4ea656d`.
The manifest records source-file identities, reports,
all-file digests, recovery artifacts and commands.

This is a bounded part of #817. Structural migrations, data-bearing changes,
registration transitions, extensions, dynamic apply, repair and the full
configuration corpus remain open. In particular, PG created indexes still
consume the legacy physical-table projection with its SQL Server key bound;
the available shared lossless-index projection needs a separate measured PG
adaptation. No claim about that gap is made by body-only publication.
