# Evidence before implementing the transition

## Owned defined types

The compared active and target metadata retain the two defined-type owners and their common members. The reference type adds exactly one base catalogue reference. The object type adds the corresponding catalogue object. The object type is used by a write-event subscription. The reference type is used by dimensions in three extension-owned information registers.

Read-only inspection of the active MSSQL database on 8.3.27.2214 resolved the catalogue and the three table and dimension pairs from their metadata identities through DBNames. Every dependent physical table already uses the extension suffix. Each affected dimension stores four non-null components.

| Component | SQL type | Meaning |
| --- | --- | --- |
| TYPE | binary(1) | Value discriminator |
| T | datetime2 | Date value |
| RTRef | binary(4) | Reference table identifier |
| RRRef | binary(16) | Record identifier |

The catalogue's reference table number is already allocated in the main configuration. These observations give a concrete hypothesis that the width of a stored value can stay the same. Cache entries, schema generations and routing still require an after-state measurement. The acceptance test must query these data after applying the transition, exercise the event with an object from the new source and verify both old and new reference values through 1C.

Building and exporting with a supplied main-configuration context emitted the added member as an external TypeId. The TypeId was matched against the generated identity of the catalogue member in the base metadata. Substituting the ordinary symbolic reference in the staged source passed round-trip validation. The schema gate then refused the owned type before staging. The implementation must preserve this identity across both input representations.

## New adopted descriptors

The active extension consulted on two WMS test databases has the same narrow common-module footprint. The target adds borrowed metadata with empty child lists, borrowed metadata with children or forms, and new owned objects. A full staging test stops at the first new adopted catalogue with an empty child list. This symptom covers only the first refusal. Capability coverage must account for the remaining changes before any whole-package claim.
