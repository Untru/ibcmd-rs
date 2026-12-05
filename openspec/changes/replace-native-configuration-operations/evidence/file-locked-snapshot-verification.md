# Descriptor-bound File snapshots and publication — #817

Historical verification on Windows, 2026-12-01. This increment connects the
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
