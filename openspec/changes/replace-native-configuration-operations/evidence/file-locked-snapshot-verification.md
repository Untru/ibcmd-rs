# Descriptor-bound File snapshots and publication — #817 / #864

Historical verification on Windows, 2026-12-01, from `9722d4927`. This increment connects the
File physical reader to the shared configuration snapshot. It does not
implement or claim the complete File configuration apply.

## Contract

`snapshot::file::read(&mut WriteSession)` reads CONFIG, CONFIGSAVE, PARAMS,
FILES, DBSCHEMA and SCHEMASTORAGE through the descriptor that already owns
the writer lock. Physical descriptions are available through read-only
`WriteSession::table` / `tables`; no second source descriptor is opened.
Schema fields are selected by their validated names and physical types,
including N(10) integer fields and image fields, rather than ordinal slots.
The reader preserves every stored configuration part, header and File BCD
timestamp, validates the shared snapshot, and checks the complete physical
file/filesystem identity before and after the reads.

The returned `FileSnapshot` contains the configuration and exposes its source
identity. `mutate_at_snapshot` / `mutate_at_snapshot_guarded` recheck that
identity on the held descriptor before work and after the final caller
callback. The existing lock, binding, permission, verification and backup
gates remain in the same publication path.

## Tests and guards

- Failing first: `cargo test --offline -p ibcmd-config-apply --test file_snapshot`
  failed with E0432/E0599 for the absent reader and snapshot-bound mutation API.
  The only lockfile change is the existing workspace FileDB dependency.
- Six File snapshot integration tests cover applied/empty native fixtures,
  complete physical headers and parts, incomplete parts, a header change,
  a distinct filesystem identity with identical bytes, final caller refusal,
  successful bound publication, duplicate schema ids, pending state and
  multiple published schemas. Two unit tests validate field selection by
  name, native types, duplicate columns and noninteger values.
- A descriptor-clone fault injection changes a source byte in the final
  callback. Publication is refused with the source-snapshot error; only that
  injected source edit remains, the previous backup is untouched, and no work
  generation is published. Removing only the final identity check makes this
  test fail; restoring the check makes it pass.
- `cargo test --locked -p ibcmd-filedb -p ibcmd-config-apply`: **295 passed**,
  **0 failed**, **0 ignored** (FileDB 67; configuration apply 228).
- `cargo clippy --locked -p ibcmd-filedb -p ibcmd-config-apply --all-targets -- -D warnings`:
  passed. Package formatting and diff checks passed.
- Physical-adapter guard: passed. Its scanner reports zero occurrences in
  the new reader. The baseline delta adds that one empty file entry and
  preserves every existing entry and occurrence unchanged; review of this
  inventory addition remains part of integration review.
- OpenSpec strict: passed. Full integrated CI and Linux execution were not
  run in this component worktree.

## Separate native reopen oracle

The following is historical evidence from the original commit `9722d4927`.
Its standalone diagnostic examples were not copied into #864; the commands
below refer to that historical tree only. #864 does not run native tools.

Two laboratory executables are built from these crate sources:

```text
cargo build --locked -p ibcmd-filedb -p ibcmd-config-apply --examples
```

| Executable | SHA256 |
|---|---|
| `general_native_probe.exe` | `cbc3d595016adef501bcb4f072ba18738113863513a5b7d24ad8dce6e6ba1d4b` |
| `file_snapshot_probe.exe` | `bab6d5173c1360cd717b82ee5527a3cf9001b5e4cc52233e6aba64654bff4a99` |

The candidate reader and writer run with empty PATH and platform-discovery
environment variables removed. They contain no native-tool calls. Native
`ibcmd` runs separately as an oracle, with a unique data directory per run.
The immutable laboratory manifest records binary hashes, exact source-file
hashes, commands/results, source identities, row counts and every exported
file hash.

The writer publishes unchanged CONFIG, redefined DBSCHEMA, redefined
SCHEMASTORAGE with a second numeric index, and a separate 256-row physical
control table with two indexes, including duplicate nonunique numeric keys.
All changes share one generation. The control table is an engine-storage
probe, not a registered application metadata object.

| Native profile | Candidate reader / writer / reader | Native reopen/export | Equal files | Missing / extra / changed |
|---|---|---|---:|---:|
| 8.3.27.2214 | all exit 0 | exit 0 | 5 / 5 | 0 / 0 / 0 |
| 8.5.1.1150 | all exit 0 | exit 0 | 5 / 5 | 0 / 0 / 0 |

Both comparisons include ConfigDumpInfo.xml. Each backup hashes exactly to
the complete pre-publication file. The semantic configuration fingerprint
is unchanged while the full physical source identity changes after
publication, as expected from new table objects and root descriptions.

The repository's tiny fixture requires 8.5.1 and is correctly refused by
8.3.27. A separate compatible synthetic 8.3.27 oracle base was therefore
prepared from the existing clean-room 2.20 source. That preparation uses the
native tool solely to establish the reference fixture; the candidate
operations do not invoke it or implement apply through it.

This proves the measured general-storage publication can be reopened and
exported on both profiles. It does not prove a complete own bootstrap,
application-object registration, or native querying of every control-table
index. Those end-to-end apply checks, broader key encodings, VB and old-page
reclamation remain open in #817.

## Scoped extraction (#864)

The original File snapshot reader and publication checks from `9722d4927`
were extracted onto the reviewed general-storage base `6b614e1b`, without
copying its unrelated intervening PostgreSQL or first-configuration changes.
All existing general-table validation remains in the common mutation path.
The new service reader uses that base's strict raw-description check for
DBSCHEMA and SCHEMASTORAGE. The semantic fingerprint check from `d6e6e93a4`
binds the returned configuration as well as the physical source; the later
raw recovery and projected-snapshot admission are not part of this increment.

Failing-first verification on Windows:

- With only the newly recovered final-callback test on the base, the build
  failed with E0599 for the missing `mutate_at_snapshot_guarded` API.
- With the API recovered but its final source recheck omitted, the same
  test failed: the final publication reached the Windows descriptor lock
  error instead of refusing the changed source snapshot. Restoring the
  explicit recheck produced the expected refusal and preserved the prior
  backup, with only the test's deliberately injected source edit remaining.
- With the older recovered reader, an edited in-memory snapshot returned
  `Ok(())` from `require_current` despite having a changed header. The
  independent semantic fingerprint check now rejects that case.

Current scoped runs, using only the checked-in tiny/empty file fixtures and
no native or SQL server processes:

- `cargo test --locked --offline -p ibcmd-filedb`: 72 passed (40 unit, nine
  general-table, 16 native-fixture, seven Windows).
- `cargo test --locked --offline -p ibcmd-config-apply --test file_snapshot`:
  eight passed, including an actual stored service field-order change and
  the in-memory edit refusal. A rejected final callback and a different
  source identity leave exactly the original data and old backup files.
- `cargo test --locked --offline -p ibcmd-config-apply --test snapshot`:
  12 passed.
- `cargo test --locked --offline -p ibcmd-config-apply --lib snapshot::`:
  four passed.

The policy baseline adds only the historical empty `snapshot/file.rs`
inventory record; the full refreshed inventory was not accepted because it
would change unrelated records. Every previous record remains unchanged.
Workspace formatting, the physical-adapter guard and strict OpenSpec
validation passed. All-target FileDB Clippy with warnings denied passed.
The combined `cargo clippy --locked --offline -p ibcmd-filedb -p
ibcmd-config-apply --all-targets -- -D warnings` run was blocked by
unchanged `ibcmd-xml/src/source_defaults/structural_forms.rs` lines 365 and
368 (`clippy::nonminimal_bool`). The independent full workspace CI run on
exact base `6b614e1b` reproduced both errors; this increment does not change
that file or claim the combined lint gate passed.
The new increment makes no native reopen, Linux execution, full apply or
complete integrated CI claim.

### Review correction: complete session metadata comparison

The writer now uses the parsed locale and complete table inventory returned by
the existing descriptor validation. Table value equality includes ordered
fields, index definitions and all physical object page addresses. A comparison
with the cached session metadata is required before reading the snapshot.

The new pure table-value test first failed to compile with E0369 because
`Table` did not implement equality. After the correction, FileDB passed 73
tests and the File snapshot integration suite passed all eight tests, including
the ordinary reordered-service-column fixture. No additional file modification
scenario was needed for this value-comparison test.
