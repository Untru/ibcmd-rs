# Own main-configuration generation identity (#875)

## Contract and provenance

Base `1558934ec535e770572d38f02e7c416d94c68ff2` (tree
`5803d788ce0ef8f8f9dda236bc201120fea44855`). Recovered the measured generation
identity contract from #821 commits `0b48469b1`, `c623ab30c`, `1040ff078`,
`d39a26a9b`, without restoring the old parallel inventory implementation.
The historical native File record, in
`c623ab30c:openspec/changes/replace-native-configuration-operations/evidence/generation-id-native-controls-20261203.md`,
documents both 8.3.27.2214 and 8.5.1.1529 (six observations, receipt SHA-256
`faaea5f748fe269ce5a8b2b961da3af33dc0e28589cbaa4f709438e3b6cb35a0`). It also
records 48 successful queries on historical integrated candidate
`bdff3959ecef34994f5d843e1bc6e8e460800e33`; those are not runs of the present
candidate. No new native executable or real SQL database was used here.

The native output is 32 lowercase hex digits of the little-endian UUID and
eight zeros. The Windows output uses LF/CRLF. The shared source activation
and effective-header selection remain those of configuration saving/export;
generation additionally requires complete DEFLATE/text framing, physically
consistent parts and mandatory root, version, descriptor and versions
records. It uses the measured native pair layout including the uncounted
tail, as already tested in the export manifest path. Equality between the
declared pair count and the physical pair count would reject actual measured
native versions lists. Unknown non-nil listed objects, unclassified stored
rows, case aliases and incomplete selected storage refuse. Neither a
temporary CF/XML export nor a research row override supplies the result.

MSSQL retains a dedicated own TDS session and a serializable transaction
with shared locks on both configuration tables. Ordinary catalog metadata
must be visible, both relations must be local ordinary tables without
security predicates, and their IDs must agree before and after acquiring
locks. This is a refusal-only completeness check for the selected database;
it neither changes authorization nor changes database security settings.
State receipts surround the read, including the confirmed rollback before
stdout. Unsupported remote/managed/extension routes refuse instead of
being silently interpreted as the main local inventory. PostgreSQL uses
its existing shared snapshot; #874 strengthens its reader independently.

## Offline verification

Commands used the pinned Rust toolchain, `--locked --offline`, dedicated
target, single-threaded selected tests, three build jobs and reduced debug
info. Tests used tiny retained clean-room/native File records, own File
creation/import and synthetic SQL reader responses; no customer databases,
live database mutation or platform process. The only additionally required
compile-time submodule fragment was the 1,332-byte pinned sanitized rights
fixture (submodule `e059932b527bc6e7e3f33916a30c225039076588`, blob
`b32193a618153c10b5d339ee83bc74c19d52e5a6`); no change to that fixture.

| Check | Result |
| --- | --- |
| `cargo test -p ibcmd-rs --test native_export_status generation_id_reads_native_main_configuration_without_mutating_file --no-default-features` on base + test | RED: 1 failed; unsupported generation-id rather than native expected success |
| Same regression after implementation | 1 passed |
| `cargo test -p ibcmd-rs --test native_export_status --no-default-features` | 14 passed; 1 pre-existing private-corpus optional test ignored |
| `cargo test -p ibcmd-rs --test native_export_status generation_id --no-default-features` | 2 passed, including refusal of a research row override |
| `cargo test -p ibcmd-dump --lib generation_id` | 4 passed |
| `ibcmd_dump` test binary, filter `mssql_dump::config_dump_info::tests::` | 11 passed (counted / uncounted pairs and existing inventory) |
| Same exact binary, filter `mssql_dump::config_save::` | 7 passed (including existing source writer) |
| `cargo test -p ibcmd-rs --test integration dropin_cli:: --no-default-features` | 16 passed |
| `cargo test -p ibcmd-rs --lib generation_id --no-default-features` | 2 passed for parser and synthetic MSSQL lifecycle/admission |
| `cargo clippy -p ibcmd-dump --no-deps --lib -- -D warnings` | passed |
| formatting, physical-adapter guard, strict OpenSpec validation | passed |

File controls assert genuinely empty, staged, applied-like promoted,
new selected stage, incomplete-stage fallback and malformed selected
inventory. Both exact profiles use own File creation/import with PATH
empty; the promotion control moves already generated clean-room rows into
their active table and is not an actual `config apply` run. Existing native
raw File fixture records prove unchanged wire output and unchanged source
bytes. The independent PostgreSQL loopback and MSSQL synthetic row controls
exercise both profile descriptors. The MSSQL lifecycle control covers
missing transaction/lock receipts, interrupted reads, unconfirmed rollback,
filtered or unknown catalog visibility, absent or changed ordinary table
IDs, and missing catalog receipt. The controls never insert or update
server data. Actual live SQL, concurrent real server locks, native Linux
stdout, and full integrated live command matrix remain acceptance work;
synthetic successes must not be presented as those measurements.

The temporary directory was checked after each completed test cycle; the
one transient compiler file observed concurrently with a final build was
gone before cleanup. A redundant debug-profile compile was cancelled and
the retained reduced-debug cache reused for the same focused final test.
The worktree, cache and temporary paths are disposable, with the test
evidence retained in this file rather than a new database or source tree.
