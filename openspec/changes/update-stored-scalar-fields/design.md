# Decisions

Keep the stored descriptor as the source of every slot which is not edited. Use the format schema's XML name, FieldId, value codec and slot accounting together. Decode the owner's identity and revision before selecting slots. Change only proven direct scalar positions. Reuse existing header handling. An absent XML tag supplies no patch. Preserve existing validation and final whole-tree verification.

A full rebuild from XML can drop opaque slots and adoption state. A list of names in a patcher duplicates the schema. Unvalidated positional replacement could write into a different revision. The acceptance tests must distinguish these failure modes using ordinary saved rows, reverse edits, stale or invalid input and two platform lines.

The 163 controls describe sample edits, not every legal combination. Historical references outside this scalar layout remain visible separately. A successful local round trip alone gives no independent evidence of platform defaults.
