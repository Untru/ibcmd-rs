# PostgreSQL nested EDS query ownership

The previous inventory-only path skipped the EDS typed child index during
ConfigDumpInfo construction. The selected object resolver also recognized
only a subset of the metadata model's already-declared owned collections.
This lost nested EDS descriptors from recursive queries and their inline
versioned child identities from inventory queries. The repair shares the
ordinary EDS name index with inventory-only reads and derives selected
ownership from the same collection schema. The EDS-specific form collections
are included in both the tolerant and strict ownership census.

## Permanent regression and gates

RED on `19981a7eed1dc6772c63a45452ed17e22148551b`:

```text
cargo test --locked -p ibcmd-rs --test integration native_export_commands::nested_eds_ --no-default-features -- --test-threads=1
```

0 passed, 2 failed: five inline children lacked canonical roles, and recursive
EDS selection emitted only the parent instead of four descriptor files. The
same tests use both 8.3.27/2.20 and 8.5.1/2.21 staged compact generated
sources. They require canonical version/child ownership, the exact descriptor
files and contents for shallow, recursive and direct selections, and an
unchanged database. No upstream fixture or baseline was rewritten.

GREEN on `619d2357be387180cbc49a772643ae828e0c91c6`:

| Gate | Result | Receipt SHA-256 |
| --- | --- | --- |
| Focused RED tests (base) | 0/2 | `1333cb1e60a1f54e6a4a2d3a6e565960740f5932e4b90c4d5fc5e923937c7d9a` |
| Focused tests (fixed) | 2/2 | `ce85dd53e2bd98df150428152475460e3c9732a4ff7299a4737de1a6da6694fb` |
| `cargo test --locked -p ibcmd-rs --test integration native_export_commands:: --no-default-features -- --test-threads=2` | 33/33 | `87d2d38c56c7268cbbf68d2953c8bfe61ef05142fbfbb5034e1a7949add019e1` |
| `cargo test --locked -p ibcmd-metadata-model --lib metadata_model::export::names::tests::` | 8/8 | `21a95321b897d608650e051a402b4c63c59e0d592474f588ca31f29a472a9bbf` |
| Physical adapter policy, unchanged baseline | PASS | `b40fcc951a5cd09672416afd034906ff4743c8939439c8b6071ca166f47e6d07` |

## Frozen PostgreSQL native references

Build-info reports exact commit `619d2357be387180cbc49a772643ae828e0c91c6`,
dirty=false; sealed binary SHA-256
`dcf4f3d5778e0870cb15db1bfd8e93c95b95af5a90b945f8bfd183c941440fb6`.

The independently captured native 8.3.27.2214 and 8.5.1.1529 query oracle
manifest is `2e6c2b7c059c1df84020b1ab6608ce0dbcadc5d78fbcbc5a0102d1294a8922bb`.
Four fresh disposable PostgreSQL databases were restored from the pinned
native staged and applied archives. Initial full snapshots matched the
native oracle preimages after accounting only for the new database identifier
and relation OID/filenode values. The candidate ran with platform tools,
platform environment and PATH absent. No native query reference was regenerated
from candidate output.

| Query class (explicit/implicit profile, both stages and profiles) | Payload result |
| --- | --- |
| info | 8/8 exact |
| status same / changed / short | 24/24 exact |
| selected shallow Catalog | 8/8 exact |
| selected recursive EDS | 8/8 exact (4 files each) |
| selected recursive Configuration | 8/8 exact (8 files each) |
| unknown object with absent or occupied output | 16/16 same native failure exit and unchanged output |

All 56 successful queries matched the native payload file bytes without
normalization. Negative queries preserved absent output or the existing
sentinel byte for byte. Full raw and physical before/after snapshots matched
on all four databases, and all owned disposable databases were dropped.
Normalized CLI diagnostics matched 64/72; the remaining eight occupied-output
cases report an unknown object instead of the native directory-not-empty
diagnostic. Log comparison normalizes CRLF/LF, destination spelling and
the tool's documented implicit-platform warning only; it does not normalize
the exported payload.

| Replay receipt | SHA-256 |
| --- | --- |
| Aggregate | `2eb67fd0be2b9f547a2bced6f058958424f738c8036a7bfbe16216fc5e059fa7` |
| PostgreSQL 2214 | `6704adbfa5b8448dda0caff83301989437fbcd2c49150a3831a78174196b615f` |
| PostgreSQL 1529 | `96556f987b7860f74da393efa95da8d150419afc3a71589c8412480219fabb33` |

## Selected-output diagnostic closure

Independent compact PostgreSQL 2214 and 1529 native controls restored the
same staged archives, then queried known and unknown objects with absent,
empty and occupied output. A known object succeeds with an absent or empty
directory. Both a known and an unknown object fail on an occupied directory
with the directory-not-empty diagnostic, preserving the sentinel. An unknown
object with an empty destination reports the unknown object. Both full
database snapshots were unchanged. The 10-control native receipt is
`1dc5ed2cbb3871e5f1c009dea1bb9892f70e4395f2d458fce6b24abf1fcd4f80`.

The permanent regression
`objects_occupied_output_precedes_name_resolution_and_preserves_files`
failed first on `619d2357b` for the measured diagnostic precedence (0/1;
receipt `4e9ff6ee9252eadb80e22a6dbc93bfc31f62a8b40fc6f06730a095ffb4c4e400`).
On `751da8620926a09b425d71fdb89adb59d4f0c831` the selected native query
checks output occupancy before selecting stored names and again before
publishing. The custom/editor API is unchanged. The nested descriptor
negative also retains an absent-destination route to exercise conversion,
not just the new directory refusal. The complete native query integration
suite passed 34/34 on this commit, receipt
`d8323c84582f5a82f29e91ad8fe29648cb80387f3d738f1b881f88c13ac411f5`,
with the physical adapter policy guard passing unchanged.

Final sealed candidate build-info identifies the exact `751da8620` commit,
dirty=false and binary SHA-256
`63624b848f02537246ca4999d1eee4aead69f0fade23a9dfd5f9952c4b6870e8`.
The complete frozen staged/applied replay now matches all 72/72 queries
including normalized logs, exact payloads and exit status. The additional
20/20 selected-output comparisons also match exact output file bytes,
destination existence, exit status and normalized diagnostics across the
two profiles and explicit/implicit runtime selection. No candidate uses
native executables. All six restored databases have exact unchanged raw
and physical snapshots, and all owned databases were dropped. Only console
line endings, destination spelling and the documented implicit platform
warning are normalized when comparing diagnostics.

| Final replay | SHA-256 |
| --- | --- |
| Staged/applied, 72/72 | `38336fa934985f369c79fcbf68efd83f85db9bd9dea7e1fe94c9e49918a76c77` |
| 2214 staged/applied, 36/36 | `82d439f216f1ec6c531fec0de939c1fc4ff93c6047f7937cc25d1abb43e88d22` |
| 1529 staged/applied, 36/36 | `d228f089e9ad040afb22feafd2eab0f6616f103c0e81318a2c6e4e1806a43e66` |
| Selected-output controls, 20/20 | `20e3b84f67a4b3bd337f22b35432c7435b2775b01e7571cb8fa08a27a2562f92` |
| 2214 selected-output, 10/10 | `e10d3b9cb5d411a7424557e0c694704121e2a9b41cb86e9ad5b2ec0b5c8cd598` |
| 1529 selected-output, 10/10 | `027d7b9eec892f932cacb2dfeb0a314750637488ec0b5865b526eb8221211847` |

## Empty database runtime profile

The empty own-created PostgreSQL 2214 and 1529 controls have zero Config
and ConfigSave rows, identical DBSchema/SchemaStorage bytes and matching
core relation layouts. The creation-era `ibparams.inf` stream has distinct
profile-specific forms; it does not establish which native executable would
later read the empty database. A creation profile is not a runtime profile
or a configuration compatibility requirement. Thus the empty 1529 inventory
is confirmed exact with explicit `--platform=8.5.1.1529`; an unspecified
runtime retains the documented 8.3.27/2.20 assumption and warning. Do not
claim implicit empty 1529 parity. Nonempty 1529 staged/applied controls did
match with both explicit and implicit profiles, as recorded above.
