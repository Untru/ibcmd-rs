# Design

## Check the initial mapping separately

[File creation](../../../src/infobase_create.rs) takes the schema from the
empty File image and writes generated PARAMS. The reported Russian image
declares STTSettings as 1 while the [initial DBNames](../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt)
assigns 45. Use this as a regression case. Verify the complete mapping for
a fresh File base before and after first publication. Keep the existing
rules for numbered fields, duplicate allocations and unnumbered subtables.

Preserve [allocation validation](../../../crates/ibcmd-config-apply/src/portable/structural.rs)
on existing bases. A conflicting relation must identify the physical table,
its declared number and its DBNames number. Automatic renumbering could
redirect existing references. A corrected seed alone proves neither property
change.

## Classify each transition under the File lock

Use the held snapshot, exact target build and existing registration,
extension and generation checks. Bind one retained Catalog by UUID to its
active and staged descriptors, versions and stored table. Account for the
whole stage, including the deletion list and unrelated rows. Reject changes
outside the measured case.

Compare the actual fields and indexes with the current DBSchema and main
SchemaStorage, then derive the proposed layout independently for each edit.
For CodeLength, check the code type, width and affected index keys. For
LevelCount, check hierarchy settings, parent links and any affected storage.
A flat Catalog cannot demonstrate preservation of a populated hierarchy.

Reuse the [File executor](../../../crates/ibcmd-config-apply/src/file_apply.rs)
for a single guarded publication. Preserve the physical tables when the
comparison proves their definitions unchanged. A layout change requires a
verified migration of existing rows, indexes and dependent service data.
The existing additive attribute plan cannot itself establish a width or
level transition. Require separate measurements for 8.5.1.1150
before enabling either change on that build.

## Evidence

Use disposable synthetic bases. Compare active CF exports saved with
`--db` before and after apply, alongside ordinary pending exports. Check
stored rows by identity, including boundary-length codes, links, references
and unrelated fields. Record the physical differences, observed values,
generation and repeat or refusal results per build and property. Keep
unverified cases visible as limitations.
