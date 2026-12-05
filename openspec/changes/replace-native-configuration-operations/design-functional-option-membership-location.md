# FunctionalOption membership and Boolean Location on retained databases (#817)

The existing Content-only transition deliberately preserves the Location and
option membership. Changing membership or a Location must additionally prove
that the affected old and effective locations are unchanged published Boolean
stores. Merely classifying FunctionalOption as a storage-neutral descriptor
or seeing a Boolean source type is insufficient.

## Closed transition

- Decode and exactly recompile previous/effective options through their own
  complete stored graphs. Admit added/removed owned options and retained
  changes of the schema-owned Location and Content slots; preserve every
  other retained descriptor field. Account for versioned rows and exact SI
  registry membership and order.
- Resolve each affected previous/effective Location to a declared Constant
  or a declared InformationRegister resource, including defined Boolean
  types through the existing type-pattern lowering. Reject an absent,
  unbound, composite, non-Boolean or other metadata target. Its owning
  descriptor and analyzed effective store allocation must remain unchanged.
- Bind the actual DBNames allocation(s) and published DbSchema field(s) to
  the exact lowered Boolean column and concrete physical relation(s).
  Under the backend publication lock/transaction require a unique matching
  physical table definition; a logical snapshot alone is not evidence of
  physical presence. Location proof authorizes no application row writes,
  no table creation, no migration of resource types and no data copy between
  the old and new Boolean stores.
- Recompute the full inverse visibility map from both generations, including
  adding the first option or removing the last. Compare the complete prior
  CF8B5E0F plaintext and preserve packed bytes if its projection is identical.
  Refuse removed option identities still present in effective descriptor
  references; a stale reference cannot be admitted by cache invisibility.
- Publish under the existing complete Config/ConfigSave/Params/Files epoch,
  backend custody/transaction, extension and registration guards. Use the
  held physical census for admission and a physical preimage guard where
  planning and execution are separate. Preserve DBNames, physical layout,
  all application values and unrelated service/cache rows verbatim.

## Verification

- Both supported platform profiles: first/last option and multiple option
  membership, Location switching between existing Boolean stores, combined
  Content change, exact inverse and no-stage repeat. Cover unchanged Boolean
  Constant and InformationRegister.Resource stores with different actual
  allocations. The physical proof must work without scanning or updating
  all application rows.
- Refuse changed/absent/non-Boolean stores, malformed/ambiguous allocations,
  mismatched physical definitions, mixed unclassified option changes, stale
  references to removed options, drifted prior cache and stale plan before
  writing. Preserve complete physical definitions and unrelated data.
- Compact own-only File, PostgreSQL and MSSQL public import/apply/export runs
  on both exact builds; compare complete expected logical result, store
  schema/data, complete inverse cache and exact repeat. Historical native
  first-writer controls may inform shape; no new native source import/export
  and no claim of newly measured native retained-transition parity.
