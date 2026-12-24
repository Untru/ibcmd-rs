# Decisions

Use absence in the existing IR field map. This avoids copying an input mask
to every object or keeping stale provenance after an edit. Resolve the flag
through the CommonModule class and FieldSpec. Defer the implicit EDT value
only where both bindings specify the same fallback and the ordinary module
is not adopted. Otherwise the EDT reader keeps its existing behavior.

The XML reader already visits only supplied properties. New CF tuple encoding
uses the field default for a missing slot. Compilation against a base requires
a complete properties view, including this flag. Selecting one descriptor
does not select individual properties. The XML writer emits a materialized
value for this field and EDT suppresses its implicit default. Neither writer
mutates the sparse input. No missing-value rule is inferred from Server or
from an unrelated shortened module.

# Risks and checks

The separate decode_common_module_input entry point exposes sparse input.
decode_edt_mdo still returns the complete effective model to existing callers. Check the physical bit after encoding and the XML and EDT
outputs separately. Compare the module body after importing its descriptor.
Record operation-specific reference gaps independently of converter outcomes.
