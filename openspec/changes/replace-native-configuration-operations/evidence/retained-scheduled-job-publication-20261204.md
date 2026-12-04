# Retained ScheduledJob publication increment (#817)

This is an independently implemented retained-instance transition, not a
ScheduledJob membership create/drop implementation. The historical native
scope is `existing-scheduled-job-oracle-scope-20261203.md`: two exact profiles,
ten immutable File controls, 24 identical logical activation streams. The
read-only runtime override receipt covers File 8.3.27.2214; it does not prove
the customized native runtime case on 8.5.1.1529 or on the SQL backends.

All new source I/O for this increment uses the own `ibcmd-rs` product. No
native ibcmd, Designer or EDT CLI process is run. The historical controls and
their artifacts are not modified or regenerated.

## Typed contract

* Closed active/effective root descriptor graph, exact AST recompile, exact
  registered header of every retained ScheduledJob owner, and the exact five
  mutable metadata-default slots (Description, Key, Predefined, restart count
  and interval). MethodName, Use, job membership and mixed lifecycles remain
  separate, unadmitted transitions.
* Active DBNames owner allocation, exact declared DBSchema relation definition,
  complete physical numbered job-table census, exact typed complete runtime
  row census and instance ID, owner ID and predefined state. Refuse nil or
  repeated runtime IDs, ambiguous owner/table allocations, wrong owner,
  missing/multiple designated predefined rows, unexpected activation envelope
  and stale preimages. The measured schedule shape is decoded but the original
  packed schedule and every other runtime cell are kept. Unrecognized schedule
  layouts are not guessed or rewritten.
* A false-to-true toggle adds one typed default instance with identity derived
  from the exact staged generation. A true-to-false toggle deletes only the
  uniquely designated predefined instance. Metadata-only edits make no
  runtime-table write; unrelated ordinary rows and customized retained
  instances are preserved.
* File joins only the changed runtime relation's rows to the held atomic
  private-generation mutation and verifies complete value/index postimages.
  PostgreSQL uses the held inventory and existing typed physical layout
  verifier, one INSERT/DELETE and complete before/after row multisets, and a
  separately versioned recovery artifact that reconstructs the original typed
  transition from the saved source and before rows. Exact inverse restoring
  DML and original physical preservation proofs are checked before commit.
  SQL Server binds the complete inventory and row values with exact transaction
  locks, including YearOffset, verifies shape and excludes unclassified
  relation behavior, performs one INSERT/DELETE only, and checks the full
  resulting census before commit. Runtime membership writes use the existing
  explicit SQL Server backup policy; the recovery artifact includes an
  immutable complete before/after runtime journal. The ordinary Config/cache
  artifact alone is not a claim that runtime rows can be independently undone.

## Directed evidence

RED on the pre-implementation spec checkout: `cargo test --locked -p
ibcmd-restructure-engine --test bootstrap
retained_scheduled_job_descriptor_projection_binds_existing_registry` refused
the changed descriptor as an unrelated stored row. The original historical
candidate refusal was likewise before publication; no native test is rerun.

GREEN: `cargo test --locked -p ibcmd-config-apply --lib scheduled_jobs --
--nocapture` passes the directed eight-case (two profiles × four membership
transitions) shared/runtime/MSSQL-rendered and PostgreSQL recovery replay
regression. It challenges absent/extra physical relations, wrong metadata ID,
malformed activation, unexpected predefined cardinality, stale row data,
missing backend census, and incomplete recovery preimages. These are planner
and SQL-rendering proofs, not live SQL execution receipts.

The policy inventory admits four new source paths with **zero** UUID,
name-special-case or XML-policy occurrences; all prior file records and
fingerprints are unchanged. No policy relaxation is used.

`cargo fmt --all --check`, the complete physical-adapter policy guard and
`cargo clippy --locked -p ibcmd-config-apply -p ibcmd-restructure-engine
--all-targets -- -D warnings` passed in the isolated target directory.

The isolated generated File lifecycle regression uses own CF bootstrap/load,
own apply and own export. The actual clean candidate's `build-info` reports
commit `ebc7a343988d804e6941d1e21074454169189ef7`, `dirty=false`; binary
SHA-256 `791962c67d0135bcacb48168512b06b2632bd988b5b03ec44f19e8703a6b7790`.
`cargo test --locked -p ibcmd-rs --test integration
file_infobase::retained_file_scheduled_job_runtime_lifecycle_on_both_exact_profiles
--no-default-features -- --nocapture` passed 1/1 (27.22 s), exercising **both**
8.3.27.2214 and 8.5.1.1529. Each generated disposable base retained a
customized predefined instance and an unrelated ordinary instance: three
malformed preimages refused without one changed byte, the metadata-default
edit preserved both complete rows, Predefined off removed only the designated
runtime instance, Predefined on produced a fresh descriptor-bound instance
without changing the ordinary one, repeated no-stage apply kept identical
database bytes, and own final XML export verified the new metadata.

The narrow engine suite `cargo test --locked -p ibcmd-restructure-engine
--test bootstrap scheduled_jobs::` also passed 5/5, including the exact raw
retained projection and rejection of unmeasured Use change, initial typed
seeds, multiline text and unbound handlers.

## Retained XML source overlay

RED: the directed
`file_infobase::retained_file_scheduled_job_xml_overlay_on_both_exact_profiles`
test on the runtime checkpoint with only the new regression present
(`build-info` commit `ebc7a343988d804e6941d1e21074454169189ef7`, dirty=true,
SHA-256 `fdb8129a43532ed9a50319a127348a608cd05fd1395ddb449b00e8434a0c6006`)
refused the first existing XML metadata-default stage before apply, with
`the loaded file does not export back to the edited tree` naming the synthetic
ScheduledJob descriptor. This reproduced the legacy header-only overlay loss.

The source correction routes only a selected, non-adopted ScheduledJob
descriptor through the existing exact active AST reconstruction proof in
`offline_compile.rs`, then its complete typed descriptor writer. An
unrepresented old stored field refuses the edit; no header-patch fallback
can silently lose a default. This does not designate the job registry-only,
admit new lifecycle semantics at apply, or disable the own readable-roundtrip
gate. A body-only edit does not acquire this descriptor-replacement route.
