# File first-configuration executor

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
