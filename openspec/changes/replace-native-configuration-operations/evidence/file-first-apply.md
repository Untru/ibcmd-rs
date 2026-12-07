# File first-configuration executor — #817 / #870

Historical component evidence below is from `d6e6e93a4` and `8b12ccd30`.
This increment connects the real File CLI to the shared immutable
`PublicationPlan`. It is not completion of the File apply acceptance in #817.

## First-environment admission regression

Independent review reproduced successful first-main publication with an orphan
ConfigCASSave payload. Full-file identity binds those bytes but does not classify
the pending extension state. Runtime regressions also showed that the public
`apply_plan` path could bypass CLI-level checks and an empty forged registry
description could be trusted as absence of extension records.

The executor now checks first-application environment admission under its held
descriptor. ConfigCAS and ConfigCASSave use the checked native CONFIG layout and
full record reads. ExtensionsInfo, ExtensionsInfoNGS, ExtensionsRestruct and
ExtensionsRestructNGS require the native fields derived from the independently
retained core creation schema before their actual records are read. Non-main
SchemaStorage state also needs an extension-aware first transition. None of
these unresolved states is silently treated as an empty environment.

Tests cover both CAS tables through the high-level and direct public executors,
all four live registries, all four forged empty registry definitions and an
idle non-main schema row. Every refusal preserves complete file and prior backup
bytes. Positive first publication and the existing snapshot reader still pass;
there is no blanket ban on reading an existing configuration with extensions.
An extension-aware first publication remains open acceptance work under #817.

## Publication and recovery

`ibcmd_config_apply::file_apply::apply` reads configuration and service state
through the descriptor owning the File writer lock. The shared planner owns
configuration promotion, service generation and logical schema changes. The
File adapter supplies native field/index descriptions and named-field records.
It does not interpret SQL or start an installed platform executable.

One `mutate_at_snapshot_guarded` call publishes Config, ConfigSave, Params,
Files, SchemaStorage, DBSchema and all newly created application definitions.
The writer reads the complete result back, verifies records, indexes and root
definitions, and checks unchanged original pages before publication. The
physical source identity covers unrelated application records as well as the
configuration snapshot; it is checked again immediately before replacement.
The complete pre-apply file remains the recovery copy. A prior recovery-work
artifact is refused and preserved.

The semantic snapshot also retains its original private fingerprint: editing
its public configuration value cannot reuse the physical binding. An empty
stage returns success without clock changes, file replacement or backup changes.

## Measured evidence

- Failing first: the actual CLI create and import succeeded with empty PATH;
  apply failed at the former unsupported File route. The completed test now
  runs create, import, apply, export and repeat with empty PATH. Its XML equals
  the retained native tiny export except ConfigDumpInfo generation identities.
- Root `file_infobase::`: 23 passed. Changed malformed/unsupported CLI test:
  1 passed. Locked snapshot/executor/recovery suite: 11 passed. Physical field
  and index adapter tests: 2 passed.
- Six separate candidate cycles passed: tiny configuration, nondefault root
  and module properties, and two catalogs plus a document on each of 8.3.27
  and 8.5.1. Every create/import/apply/export/repeat command exited zero;
  repeated apply preserved both complete file and backup bytes.
- For each physical case, all sixteen inflated `.si` rows and DBNames exactly
  matched the independently retained Windows native File reference. All three
  physical application table descriptions, field roles and index definitions
  matched, including primary-index order. The adapter keeps the original
  DBSchema integer precision rather than guessing it from SQL Int/BigInt.

The committed Linux tiny and Windows default-button references serialize the
same twenty-six empty TypeSets with different outer iteration orders. The
test explicitly proves both generated-type graphs empty, compares the generated
TypeSets bytes to the Windows native reference, and separately checks Linux
membership. The other fifteen service rows match the Linux tiny bytes. This
is disclosed reference provenance, not a claim of byte equality to both writers.

## Acceptance still open

The independently created Windows native base and the own-created base have
different initial system-table order/identifiers in DBSchema. Their complete
schema hashes are therefore recorded as different; the current measurement
does not call that exact schema parity. Native apply/export of a copy of the
same own-created pre-apply source remains to be measured when native oracles
resume. The original pre-apply copies are preserved for that measurement.

Subsequent configuration changes still need the shared transition planner and
typed data migration. Other metadata families, nested attributes/sections,
extension apply, forced dynamic apply, nullable index keys and bounded File
variable-binary fields remain open work. They are not delegated to native
ibcmd and are not claimed complete by these first-configuration results.

## Scoped extraction (#870)

The bounded executor is recovered from `d6e6e93a4` and `8b12ccd30`, on
the integrated reviewed foundation `1e539c6a`. It keeps the complete locked
metadata comparison from #867 and verified general storage from #862.
Existing-configuration mutation and later extension/seed/recovery admission
are deliberately excluded. First-environment checks validate the current
raw descriptions, actual CAS rows, all four extension registry layouts and
records, and the main schema census; no extension or host-owned state is
generated. No credentials/session termination mechanism is added.

The File index adapter additionally uses the retained lossless declared-index
expansion from `9ea2fda70`: SQL Server's existing count lowering remains in
its existing wrapper, never in the File description. The File timestamp is
sampled once through the local publication clock from `4226a38d7` (no new
dependency or platform process). The combined create path from `7561de7b2`
is admitted only for an explicit File path and reuses the exact requested
data-file leaf and creation profile; non-File parser behavior is unchanged.

The actual CLI regression was first red on the exact foundation: create,
import and staged export succeeded with PATH empty; config apply reached the
old unsupported File route (exit 1). The synthetic 2.20 source uses its
measured namespace vocabulary; the no-verify override is not used.

Current platform-free tests exercise 8.3.27.2214 and 8.5.1.1529 using the
existing tiny Language/CommonModule sources and four clean CovTemplate
Catalog/Document descriptors from pinned `1c-fixtures` commit
`e059932b527bc6e7e3f33916a30c225039076588`. Neither platform executable nor
SQL server is launched. Both profiles create, import, export the staging
tree, apply, export the active tree and repeat. The two generated application
table definitions are present, empty and index-verified. Stage is empty,
the sixteen SI rows are present, the backup is exactly the pre-apply file,
and repeat changes neither database nor backup. Staged/active exports match
byte-for-byte except ConfigDumpInfo generation identities. Combined File
create/import/apply and create/CF-load/apply also work on both profiles,
including an explicit non-default `.1CD` leaf. Their ordinary XML payloads
compare identically (excluding ConfigDumpInfo).

The current component suite covers inert CAS/registry refusals, forged empty
registry descriptions, extra non-main schema state, malformed staging,
unrelated application record and index preservation, stale physical identity,
and an interrupted backup work file. The physical adapter explicitly tests
retaining an 18-column unique File index while the SQL projection remains
16 columns and nonunique. All tests use temporary directories removed by
their guards; no full base or fixture clone is retained.

Final scoped Windows results:

- `cargo test --locked --offline -p ibcmd-filedb`: 73 passed.
- `cargo test --locked --offline -p ibcmd-config-apply --test file_snapshot`:
  15 passed.
- `cargo test --locked --offline -p ibcmd-config-apply --lib file_apply::`:
  three passed.
- `cargo test --locked --offline -p ibcmd-rs --test integration
  file_infobase:: --no-default-features`: 25 passed, including both-profile
  ordinary and combined create tests and the checked refusal after a
  successful staging of a retained CommonForm CF. The refused combined
  command reports the created base separately and preserves its stage and
  backup; the active configuration remains empty.
- `cargo test --locked --offline -p ibcmd-rs --test integration
  dropin_cli::unsupported_options_and_malformed_lines_are_refused
  --no-default-features`: one passed, using the own File route for the missing
  base error.
- Workspace format, physical-adapter inventory and strict OpenSpec pass.
  Only the three historical empty inventory entries for the new File
  executor modules were added; every preexisting entry remains unchanged.
- `cargo clippy --locked --offline -p ibcmd-filedb -p ibcmd-restructure -p
  ibcmd-config-apply --no-deps --lib -- -D warnings`: passed. The independent
  full workspace check still owns the required dependency lint gate.

The current evidence does not establish complete native platform reopen or
byte-identical schema/service parity on either platform, Linux execution,
other metadata families, existing-configuration changes or full integrated
CI. These remain separate acceptance work.

## Independent review follow-up

Base of this follow-up: `c9a2040e3e47fb1a9fccd7de740503e5afcad45e`.
Two failing-first controls reproduced the review findings before editing
production code:

- `cargo test --locked --offline -p ibcmd-config-apply --test file_snapshot first_file_apply_refuses_native_fields_with_unclassified_registry_indexes -- --test-threads=1`
  failed (0 passed, 1 failed): the executor returned a successful
  `FileApplyReport` for an empty registry with all correct native fields but
  the retained index removed.
- `cargo test --locked --offline -p ibcmd-rs --test integration file_infobase::own_file_first_apply_requires_platform_for_nonempty_stage_even_at_low_compatibility --no-default-features -- --test-threads=1`
  failed (0 passed, 1 failed): create/import succeeded, then the
  unnamed first apply was admitted for 8.5.1.1529 at 8.3.27 compatibility.
  Only the source's main CompatibilityMode was changed; normal import
  verification remained enabled.

The independently retained 8.5.1.1150 `empty.1CD.gz` native File description
has the exact ID reference indexes for the two ExtensionsInfo registries
and both ordered indexes for each ExtensionsRestruct registry, with the
fields, prefix lengths and uniqueness represented by the independently
retained 8.3.27 creation schema and the File renderer. Admission now compares
both complete fields and complete index definitions before reading records.
The negative regression removes a real index from each of the four empty
registries and exercises both the high-level and public plan executor;
all eight refusals retain the source and its prior backup bytes.

The shared root codec evidence explicitly distinguishes compatibility,
stored tuple shape and platform. 8.5 reads 8.3 tuples and can produce a
76 tuple at compatibility 8.3.27; `version` follows compatibility rather
than target engine. No engine profile is inferred from those properties
or from opaque instance-owned Params. A nonempty first stage requires
`--platform` naming 8.3.27/8.5.1 or an explicit `platform-version` in
settings. Source XML version alone, including settings XML version, does
not identify the target. Combined creation continues to use the actual
created profile; a checked empty stage needs no publication profile.

Final scoped Windows verification:

- `cargo test --locked --offline -p ibcmd-config-apply --test file_snapshot -- --test-threads=1`:
  16 passed, 0 failed, 0 ignored.
- `cargo test --locked --offline -p ibcmd-rs --test integration file_infobase:: --no-default-features -- --test-threads=1`:
  26 passed, 0 failed, 0 ignored. This includes real own CLI create/import
  on both supported platform profiles, with 8.5.1 kept at 8.3.27 compatibility,
  rejection of both omitted and XML-only (CLI/settings) target selection
  before file/backup replacement, admitted publication with explicit
  CLI/settings target, and unnamed read-only repeat preserving exact
  database and backup. Existing combined create/import and create/load
  with apply continue to pass on both profiles with PATH empty.
- The original physical-adapter baseline is unchanged; formatting, policy,
  strict OpenSpec and Git whitespace checks pass.

No new dependency or external platform executable was used. These are
own-File publication results, not new native File parity measurements.

Integrated review additionally reproduced a named File database binding
being ignored (`first_file_apply_honors_explicit_path_bound_platform` RED).
The shared first-publication selector now accepts explicitly declared CLI,
legacy JSON, database-bound, environment and global settings targets according
to established precedence; it never infers the target from source dialect,
compatibility or an unspecified default. Windows canonical and conventional
path spelling select the same binding, and conflicting equivalent bindings
are refused. The actual File regression passed for standalone apply and
combined create+import+apply on 8.5.1.1529 using a path binding overriding
the global 8.3.27 setting. Four deterministic settings tests passed, including
server-qualified PostgreSQL binding and XML-only/default refusals. This adds
no new platform/runtime dependency.
