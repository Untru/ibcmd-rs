# First-install held main-source binding (#840), 2026-12-07

Base: `fa8a3b88d4a416be39681d8ed07bdd91eff28696`. Implementation commits
`4042b5db9de4e9ccd4bb53900209e74d83bfc134` and review correction
`9f4ec6575d5c623155d6b361d13b1ca81cd17c97`, tested implementation tree
`0c5be9d30b1157ea6746572da1c3d851c9d140f8`. Final no-default-features
`ibcmd-rs 0.9.0` executable SHA-256:
`899CABBB18486E3E3CFFF605CC35EB2C73F056D0C455E363B4BA5F4FD1EA3C44`.

The preflight previously verified an authored extension and an explicit target's
ordinary registry independently, but its supplied main source could be unrelated
to that target. The new route captures the complete active main rows in the same
held File descriptor or admitted SQL snapshot as the registry. Both main tables
and physical multipart receipts, ordinary inventory, a nonnil generation, exact
descriptor graph and the stored source dialect are checked. The main source is
compared to the strict own export's path and content digests, with no output
directory written. Only root `ConfigDumpInfo.xml`, generation bookkeeping rather
than an authoring source, is excluded. Missing, changed, duplicate or extra
source assets refuse. The sink does not normalize the submitted source; it uses
the existing filesystem module projection on emitted `.bsl` bytes only.

The generic full-asset audit on the initial clean-room active File state reported
exactly three `source_asset.discovery.metadata_decode_miss.object_code`
entries (`root`, `version`, `versions`). These are independently validated
ordinary configuration service records, not XML/BSL assets. The dedicated
source-only gate accepts exactly that complete, fully accounted diagnostic set
after the ordinary inventory and service/descriptor parsing; all other missing
and opaque reports still fail. The generic export gate's behavior is unchanged.

The standard explicit MSSQL diagnostic certificate opt-in uses the existing
transport policy. Certificate validation remains the default; actual local
acceptance below used the explicit flag only for disposable localhost targets.
No server, authorization, licensing or tenant setting or record was changed.

## Failing-first and final checks

- On unchanged master with the new real File test, actual import/apply/export
  succeeded and the positive assertion failed on `target_base_source_bound`.
- The first implementation exposed the generic service-only diagnostics above,
  without suppressing the strict gate. The added focused unit test checks that
  duplicate, unknown, incomplete, and opaque diagnostic sets refuse; the
  unmodified generic full-source audit still refuses the synthetic service set.
- Independent review found the memory-vs-filesystem BSL normalization mismatch.
  With the new raw LF/no-BOM sink test before correcting that path, the positive
  assertion failed with `active main source differs ... Module.bsl`. With the
  correction, a native BOM+CRLF file matches the raw input and an unprojected
  LF/no-BOM source refuses. Real File fixtures on both profiles use ordinary
  source import → apply → export with LF/no-BOM authored CommonModule text;
  the actual exported module is the exact native BOM+CRLF projection. Matching
  binding, edited XML, edited BSL and extra source-file refusal are checked;
  afterward the database and existing backup equal their precheck bytes.

| Command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features dropin:: -- --test-threads=1` | 141 passed, 0 failed, 0 ignored at final implementation |
| `cargo test --locked -p ibcmd-dump --lib mssql_dump::config_check::tests:: -- --test-threads=1` | 3 passed, 0 failed; crate code unchanged by review correction |
| `cargo clippy --locked -p ibcmd-dump --all-targets -- -D warnings` | PASS |
| `cargo fmt --all -- --check`; `git diff --check` | PASS |
| OpenSpec 1.6.0 strict and physical-adapter policy guard + `-SelfTest` | PASS, baseline unchanged |
| `cargo xtask affected --base fa8a3b88d4a416be39681d8ed07bdd91eff28696` | identifies ibcmd-dump, covering root suites, and required full `xtask ci` |

The full integrated `xtask ci` and independent re-review remain the maintainer's
pre-merge gates; the scoped test command is not a substitute.

## Actual SQL acceptance, exact corrected binary

Each isolated local database was created via own `infobase create` using an
explicit platform and backend, then `config import`, `config apply --dynamic=disable`,
and `config export`. The small clean-room main source contained a Language and
a real CommonModule (LF/no-BOM authored BSL). With child `PATH` empty and no
research override, `extension-first-install-check --platform-profile
platform-<build> --source-dir <authored-extension> --base-source <own-export>
--temp <dedicated-empty-diagnostic-scratch>` with the same target and existing
local read-only connection parameters performed all comparisons below.

| Backend | Exact profile | Matching native XML/BSL and repeat | Stale XML, raw nonnative BSL, edited BSL | Metadata pre/postimage | Diagnostic scratch |
| --- | --- | --- | --- | --- | --- |
| PostgreSQL | 8.3.27.2214 | PASS | all refused | equal | empty |
| PostgreSQL | 8.5.1.1529 | PASS | all refused | equal | empty |
| MSSQLServer | 8.3.27.2214 | PASS | all refused | equal | empty |
| MSSQLServer | 8.5.1.1529 | PASS | all refused | equal | empty |

Every positive diagnostic returned `strict_source_verified=true`,
`registry.target_base_source_bound=true` and `publication_supported=false`.
The SQL pre/postimage compared ordinary Config/ConfigSave/ConfigCAS/
ConfigCASSave/Params counts and deterministic complete row digests (including
logical name, part, lengths, attributes, times and payload), DBSchema and
SchemaStorage contents, and empty registry/restructure counts. PostgreSQL
used an ordered hash of complete row JSON; MSSQL used ordered SHA-256 row
payload receipts. No application or unrelated protected rows were read or
modified by these probes. Test administration used explicit local SQL catalog
connections to measure and finally drop only the uniquely named lab databases.

The initial candidate `4042b5db9` (SHA-256
`FDA054BA5E5276AB0B881BBEBF3AA24DA030B1B8B8D9A212384F50E412820EBC`) also
completed the matching-reference, stale XML, repeat and unchanged metadata
checks on all four cells with a smaller Language-only main fixture. Its first
harness mistakenly included normal setup/apply recovery files in the final
diagnostic scratch check; all four cases were cleaned. A repeat with separately
owned setup and diagnostic directories gave 4/4 including empty diagnostic
scratch. The corrected final executable, tested above, additionally exercises
both module-format and module-content refusals. All three harness passes used
separate unique database names and removed them before continuing.

## Immediate cleanup receipts

Every row below is an initially absent, uniquely named disposable database.
`DB bytes` is catalog allocated/used size at disposal; `files bytes` is the
size of that cycle's owned source/setup/diagnostic directory. All were dropped
only after verifying zero connections, reread absent, and each exact cycle
directory removed after checking it was inside the owned lab parent and had
no reparse point. `F:` free bytes before/after were equal within every reported
cycle. C/E values differ because independent agents and SQL scratch share
the host; they are measured point-in-time free bytes.

| Cycle | Database name | DB bytes | Files bytes | C free before → after | E free before → after | F free before/after |
| --- | --- | ---: | ---: | --- | --- | ---: |
| Initial PG27 | `ibcmd_840_bind_2d7ee29ebd444d37b258ad741ebb37f9` | 10688191 | 279394 | 20146368512 → 20105773056 | 270698663936 → 270698139648 | 256384114688 |
| Initial PG85 | `ibcmd_840_bind_00f15666fe8e4e31aa2a1b1811f3be12` | 10737343 | 280417 | 20106031104 → 20124561408 | 270698139648 → 270698139648 | 256384114688 |
| Initial MS27 | `ibcmd_840_bind_de02c78f91244a228bda462a9457c6bc` | 16777216 | 35335 | 20124495872 → 20106035200 | 270698139648 → 270698205184 | 256384114688 |
| Initial MS85 | `ibcmd_840_bind_7b9c7d2b230d4435ab6e1f5ee2328603` | 16777216 | 36358 | 20142997504 → 20137881600 | 270698205184 → 270698205184 | 256384114688 |
| Repeat PG27 | `ibcmd_840_bind_9fbcf4452d4b4d679339c47fc613cb59` | 10688191 | 279411 | 20136955904 → 20136079360 | 270698205184 → 270714982400 | 256384114688 |
| Repeat PG85 | `ibcmd_840_bind_9f407f73b4f84251a7f0429e5f36684a` | 10688191 | 280414 | 20136079360 → 20136071168 | 270714982400 → 270714429440 | 256384114688 |
| Repeat MS27 | `ibcmd_840_bind_8505313c8c0840e5920103a96e607fe0` | 16777216 | 35319 | 20136136704 → 20136202240 | 270714429440 → 270714458112 | 256384114688 |
| Repeat MS85 | `ibcmd_840_bind_f7719c9577664ccd9ec91850dc9b9f27` | 16777216 | 36360 | 20136202240 → 20136144896 | 270714458112 → 270714458112 | 256384114688 |
| Final PG27 | `ibcmd_840_bind_08e7a1475e3b48f5a51dfc1882a20e2c` | 10688191 | 296596 | 20101107712 → 20104433664 | 270747484160 → 270747484160 | 257514987520 |
| Final PG85 | `ibcmd_840_bind_e3e111093a6b478284a5f34017473cbd` | 10737343 | 298539 | 20104433664 → 20086095872 | 270747484160 → 270764261376 | 257514987520 |
| Final MS27 | `ibcmd_840_bind_11f6bb04b4f34c74b73130c6cb49d9b2` | 16777216 | 52826 | 20086161408 → 20104798208 | 270764261376 → 270764261376 | 257514987520 |
| Final MS85 | `ibcmd_840_bind_304df543eada4658bc7cda70a991e241` | 16777216 | 54787 | 20104798208 → 20103184384 | 270764261376 → 270764261376 | 257514987520 |

The live lab parent `F:/ibcmd-840-parallel-20261207-live` and its four exact
children (`PostgreSQL-8.3.27.2214`, `PostgreSQL-8.5.1.1529`,
`MSSQLServer-8.3.27.2214`, `MSSQLServer-8.5.1.1529`) were absent after each
pass. The test scratch `F:/ibcmd-840-parallel-20261207-tmp` was verified empty
after all successful and failing unit cycles, including RED, and removed.
The test framework's File fixtures and backups are cleaned by its Drop guard;
their individual peak sizes were not retained. Policy scratch was verified
empty and removed after each guard cycle. The public fixture copy required
by the unchanged crate tests (1,332 bytes, exact submodule pin
`e059932b527bc6e7e3f33916a30c225039076588`) was verified unchanged and removed.
The one owned build target `F:/ibcmd-840-parallel-20261207-target` used max
three build jobs, offline cargo, no incremental artifacts or debug info.
It had 3,817 files / 3,114,043,001 bytes before final cleanup; no owned process
or reparse entry. `cargo clean` removed it and absence was checked, as for the
15,911-byte temporary harness script. Final C/E/F free before that cleanup:
20,088,291,328 / 270,763,319,296 / 257,348,091,904; after:
20,088,348,672 / 270,763,319,296 / 260,163,715,072. The clean worktree
`F:/ibcmd-840-parallel-20261207` was 106,759,708 bytes before this compact
evidence and is retired immediately after committing it; Git retains the branch.

## Remaining first-install lifecycle

The complete actual first registration and activation still require a legitimate
ordinary initial registry identity, complete before/stage/after active graph,
epoch and service lifecycle evidence. The earlier #841 and #821 retained
materials establish source/descriptor authoring and strict refusal, but do not
establish that transition independently of opaque platform-managed state.
The preflight stays read-only. No manual registry/CAS or opaque security,
instance or licensing state is fabricated. The Coverage structural update after
first install remains dependent on that verified initial registration. This
increment completes the main-reference binding prerequisite, not #840 itself.
