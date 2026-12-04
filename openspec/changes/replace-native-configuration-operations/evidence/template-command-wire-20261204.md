# Appended managed-form command wire revision

The local complete gate at `482c486f10cb6c0d52173d82e68c20d4108ff11f`
reported `compiler::bodies::form_root_tests::tests::marker_50_form_compiles_deterministically_without_base_blob`
failed: the exported command section was absent and its button emitted an
unbound raw `id:uuid` reference. This was reproduced without a platform tool
in the narrower writer test `appended_base_free_command_matches_the_declared_legacy_record`.
The generated marker-50 command was tagged revision 11 but contained only
19 members, whereas the schema-owned command reader requires the two
modern appended members for revision 11. It rejected that malformed record.

The template append writer now uses the existing measured native command
formatter (legacy revision 9, complete ordinary fields) and common command
namespace with the local command id. Retained command identities are read
from both schema-owned revisions. If the compatibility template is modern,
the record includes the measured default modern tail instead of a truncated
revision 11. The dedicated 2.21 writer remains responsible for nondefault
modern source facets. Rights, shortcut, picture, associated item and functional
option inputs of the appended command use the existing typed writers and
reference binding, rather than being silently discarded.

Executed after the fix: the targeted previously red command-record test
passed, all `ibcmd-form-writer` library tests (72 passed, one existing
ignored), all `ibcmd-form-schema` library tests (35 passed), scoped Clippy
with `-D warnings`. The targeted test verifies the legacy and default
modern record arities against `FormCommandSchema`, and proves the stored
identity is available for the retained reference resolver. The original
root-library regression will be rerun on the merged candidate; no gate or
native output baseline was changed.
