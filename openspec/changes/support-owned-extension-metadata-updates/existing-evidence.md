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

The active extension schema describes each measured dimension with value tags `E`, `T` and `R`. The `R` entry has no fixed catalogue table and stores a table discriminator. The date component is `datetime2(0)`, stored in six bytes. The affected dimensions participate in unique register keys. This gives the migration a precise admission criterion that can be checked against the logical schema and actual SQL column types.

The owner identifiers also appear in the configuration root and a subsystem's explicit content list. The generated identifiers appear only in the stored register dimensions and the write subscription. The update retains both classes of reference and verifies existing dependency descriptors. Scanning the other active extensions encountered SQL CAS manifests in formats 80313, 80317 and 80320. The stored roots pass the same header, identity, SHA-1 and entry-width checks as newer manifests. The registry also contains one enabled entry with an all-zero root and no stored manifest. Dependency scanning can read the observed legacy formats and can snapshot the empty registry entry without granting either a new publication route.

The dependency scan also reached ordinary forms in an active companion extension. A read-only ibcmd-rs export examined three ordinary bodies. Each body is a Format15 container with storage version 2 and exactly two stored elements, `form` and `module`. The first is a complete UTF-8 brace record with type patterns. The second is UTF-8 module text. The scan therefore needs a distinct reader for the ordinary container and must retain its refusal for unfamiliar layouts.

Building and exporting with a supplied main-configuration context emitted the added member as an external TypeId. The TypeId was matched against the generated identity of the catalogue member in the base metadata. Substituting the ordinary symbolic reference in the staged source passed round-trip validation. The schema gate then refused the owned type before staging. The implementation must preserve this identity across both input representations.

## Registration in a retained exchange plan

The complete ERP candidate changes the version, two owned type descriptors and one exchange plan's content. The added catalogue already has a base change-registration table. Its keys include the data separator, the node's type and reference, the message number and the catalogue reference. Existing members of the same exchange plan have byte-identical logical table entries in both schemas, matching indexes on the suffixed tables and an empty unsuffixed table. The suffixed tables retain the active queues. Their service rows use data type 1 and carry the target extension identity, a shared correlation identity and the logical queue name.

The portable planner regression uses a synthetic queue with the same field and key layout. It demonstrated a refusal before the change and verifies the generated relocation, key order, copy validation and preservation of the original physical table. The service codec round-trips a synthetic record with this framing and carries the same identities when selecting another table.

The membership-only dry run passed against the active MSSQL schema. The staging-row count and absence of the destination table were unchanged. On a disposable SQL Server database, the generated DDL preserved the exact rows across both separator values, including a `NULL` message number. A late failure restored the source rows and removed the destination on rollback. A second relocation refused to run and preserved the published rows.

The combined four-file transition was staged and activated through the CLI on a disposable 8.3.27.2214 MSSQL copy before the review refinements. Ordered hashes of all rows in the three retained registers and the relocated queue matched. The old queue was empty after relocation. The active XML export confirmed the target version and the catalogue's membership. The temporary copy, backup and registration were removed. Registration of a new value through the application remains open.

## New adopted descriptors

The active extension consulted on two WMS test databases has the same narrow common-module footprint. The target adds borrowed metadata with empty child lists, borrowed metadata with children or forms, and new owned objects. A full staging test stops at the first new adopted catalogue with an empty child list. This symptom covers only the first refusal. Capability coverage must account for the remaining changes before any whole-package claim.

A second installed extension on the same base provides a storage control. Its registry-level identity map contains the witnessed childless catalogue and enumeration adoptions and their inverse links. These adoptions have no per-owner delta in that extension. Adoptions with own fields show a per-owner delta and existing physical storage. The target extension has no allocated DBNames namespace yet. Publication must distinguish identity-only adoptions from actual schema changes and use the shared DBNames allocator for the latter.
