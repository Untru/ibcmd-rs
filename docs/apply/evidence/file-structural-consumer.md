# File structural publication

This is bounded #817 evidence for the File consumer of the shared typed S1
rebuild plan. It is not an acceptance report for every configuration operation.

## Publication contract

`file_apply::read_change_context` reads structural facts through the held
`WriteSession`. Predefined records are read from the actual schema-owned
RefSInf tables. Extension registries are checked against independent core field
and index definitions, then their real indexes and records are read. Orphan,
prepared and registered-but-unread adoption state is not represented as absence.
Existing Node and registration admission remains in place.

`file_apply::apply_plan` checks both the immutable configuration snapshot and its
whole-file context binding. The File consumer checks the original schema and
DBNames, all target owner/table operations, unchanged unrelated schema entries,
and exact shared service-row postconditions. It passes the complete typed
`ObjectPlan` slice to `migration::prepare`; SQL expressions are not interpreted.

One `mutate_at_snapshot_guarded` call publishes application definitions and
records with CONFIG, CONFIGSAVE, PARAMS, FILES, DBSCHEMA and SCHEMASTORAGE.
Prepared mutations cannot publish independently. The backup is the complete
pre-publication file. An idle repeat neither republishes nor replaces it.

## Permanent tests

`cargo test --locked -p ibcmd-config-apply` passed 290 tests, with zero failures.
Six existing tests requiring an explicitly selected external oracle/database
were ignored by their existing attributes; no test was newly ignored.

The eight new `file_apply::structural::tests` cover:

- A real compiled catalog lifecycle on source profiles 8.3.27 and 8.5.1:
  empty catalog, first attribute, populated records, widened attribute, exact
  complete planned snapshot, application values and indexes, backup and repeat.
- A late error after private-generation verification preserving every original
  byte and the previous backup.
- A sealed plan rejected after an unrelated physical change, even when the
  configuration snapshot itself is identical.
- Corrupt source application indexes rejected rather than rebuilt as valid data.
- A false empty extension registry with an untrusted definition rejected.
- Actual orphan CONFIGCAS and prepared CONFIGCASSAVE records rejected.
- A real registered extension row requiring adoption facts.
- Actual empty/populated predefined companion tables and their source schema.

The existing migration tests retain populated typed defaults, null/folder
conditions, dates, references, full declared indexes, new tables/sections,
deleted/reused physical positions, generated row versions, and rollback cases.

Other completed checks:

```text
cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings
cargo fmt --all -- --check
powershell -File tools/validate-physical-adapter-policy.ps1 -RepositoryRoot .
npx --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive
```

The policy scanner found zero occurrences in the two new production modules,
`file_apply/context.rs` and `file_apply/structural.rs`. Their two reviewed EMPTY
entries were appended; every existing baseline record was preserved.

## Retained native 8.3.27 comparison

The original clean-room native File snapshot has genuine nonuniform row versions
from normal object writes, three main records including a folder, a control
record and two tabular-section records. Its SHA-256 is
`16a57307730d7bd538c0dfe830f3dff7e1bd555f552f1e754b0056cba3614b5d`.

Before the consumer implementation, the public CLI cycle
`save -> strict CF patch -> load -> apply` failed with
`existing stage requires genuine locked structural facts`; source and prior
backup hashes remained unchanged. The patch changes only the clean-room
attribute's declared length and regenerates its version stream with the owned
archive/model codecs.

The public API then applied that exact loaded stage with an empty `PATH` and no
native invocations. All three application tables matched the retained native
widen result: every field and index definition, six raw and typed records,
physical record positions, all ordered index keys, and data-object headers
except allocation page addresses. The comparison receipt SHA-256 is
`ae9550bf7c5afd73eae6fb4bda29e5925df5fa16487a094d4bc994df9e168c65`.

The final public CLI also passed the complete owned cycle with an empty `PATH`:

```text
ibcmd-rs infobase config save --db-path=<disposable> before.cf
<strict owned CF patch: the declared string length 12 becomes 30>
ibcmd-rs infobase config load --db-path=<disposable> widened.cf
ibcmd-rs infobase config apply --db-path=<disposable> --source-version=2.20 --dynamic=disable --force --report=apply.json
ibcmd-rs infobase config save --db-path=<disposable> after.cf
ibcmd-rs infobase config export --db-path=<disposable> --source-version=2.20 <xml-output>
```

The report records two rebuilt tables, 12 configuration rows, 25 Params rows and
seven Files rows. Exported XML declares length 30. An idle repeat returned
`nothing_to_apply=true` with unchanged source and backup hashes. A separate
disposable copy restored from the exact backup applied the pending stage again;
all six resulting records and ordered keys matched the same native reference.
The original oracle snapshot remained unchanged.

The CLI binary SHA-256 is
`727f861dc1df827a7a9bcdcf4a3f5b9a7aad5d093d192f452cb4f46a7970f922`.
The receipt binds dependency HEAD and the dirty source patch SHA-256
`3601b3e1638686421d9a4675a18649bf1864aec686d47e5a9966b7c76b1cc933`;
it does not claim a final release-commit label. The CLI/recovery comparison
receipt SHA-256 is
`0d0d9112acd4f2d634679035b6565c1c135f7fdb6715fd50b222197901c75bf8`.

The native and owned index-object internal counters differ for one rebuilt
table. Ordered keys and index validation agree; this is not raw index-object
or whole-file byte parity.

## Remaining acceptance

- The subsequent [native File matrix](../../../openspec/changes/replace-native-configuration-operations/evidence/file-rv-default-matrix.md)
  measures populated 8.5.1 defaults and two populated rebuilt RV roots on both
  platforms. The bounded [multi-RV implementation](../../../openspec/changes/replace-native-configuration-operations/evidence/file-multi-rv-implementation.md)
  removes that former refusal and retains four native-free CLI comparisons;
  independent implementation review and integrated CI remain pending there.
- Registered extension adoption parsing/migration and populated predefined
  transition semantics remain shared-planner/backend follow-up work. Their
  actual state is read, not replaced by empty inputs.
- Unsupported shared methods, dropped physical tables, or unconsumed structural
  operations are rejected before publication. Full configuration-family,
  dynamic-folding and registration acceptance remains open.
- New indexed Unicode/nullable-key coverage and exact native internal index
  counters remain separate File storage acceptance work.
- Full integrated `cargo xtask ci` and independent review are merge gates, not
  claimed by this component report.
