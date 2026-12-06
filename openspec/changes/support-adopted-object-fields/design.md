# Design boundaries

The planner needs the exact active main configuration, the active and proposed extension images, the current database schema, and all other active extensions. Resolve the base object through its stored identity, not its presentation. Derive all table, field and type identifiers from metadata and name mappings; do not hardcode application-specific object names or physical identifiers.

A read-only comparison of related application copies indicates that an adopted catalog with an added field can use an extension-specific table containing the original columns and indexes as well as the added field. The original table was empty in the later copy. The copies have diverged since cloning, so they do not prove the exact transition or its atomicity. This observation is investigative evidence only and does not authorize publishing a schema change.

Before allowing a transition, obtain a controlled before-and-after witness for the exact platform profile and cover the complete schema and service state, including index definitions, data and reference preservation, extension mappings, schema and generation storage, dependent references, other extensions and concurrent sessions. Follow the user's requirement that any source import or export uses ibcmd-rs. A partial or ambiguous witness must keep the transition rejected before staging.

The implementation must preflight the whole transition, apply data and metadata changes atomically, validate the published state and make a repeated application a no-op. Unsupported removals, type alterations, physical drift and unknown dependency layouts remain rejected. Rollback tests must verify both metadata and user data.

## Offline descriptor prerequisite

The public adopted-document and additive-attribute fixtures reproduce the current refusal during offline CFE editing. Compiling the edited object as a new descriptor produces the new attribute, but also resets parent and retained-child values absent from the extension XML. In-place compilation must preserve those native values.

For the measured append-only shape, compile a donor descriptor against the source context. Copy the newly encoded owned attribute records into the existing descriptor's attribute collection, preserving the existing owner record, retained members and unrelated collections. Verify both attribute identity sequences and the resulting XML. Removed, reordered, or newly borrowed children are outside this compiler route. This does not establish a live physical transition.

## First catalogue storage relocation

The native WMS states share the same base schema and integration registry identity. In the later state, the extension schema contains the original catalogue descriptor with one appended field. The declared indexes and both tabular-section descriptors match the original entries. The physical X1 tables hold the catalogue and both sections. The original tables still exist and have no rows in the observed later state.

Plan the root and each existing section from the exact active main descriptor. Require the new root descriptor to equal the old descriptor with a single appended field. Use the existing table copy and bidirectional content checks for every modeled table. Keep the main schema unchanged and publish the extension descriptor, allocation and routing together when the complete live path is supported. The compared snapshots establish the table layout. A controlled apply and recovery cycle is still required to establish transition behavior.

A rollback-only SQL rehearsal used an isolated copy with populated tables. The plan generated the exact catalogue descriptor observed in the native extension schema. Its SQL copied 73 catalogue rows and 202 and 311 rows in the two sections. The existing bidirectional content checks passed. Rollback restored all three source counts and removed the X1 tables. The rehearsal exercised the physical SQL independently of extension registration and service-row publication.

For the observed non-indexed enumeration-reference attribute, the service writer derives the allocated field and enumeration numbers from DBNames. The correlation identity comes from existing catalogue contributors of the same extension. Register and document contributors can carry different values. A read-only check reconstructed the complete native record byte for byte using the two catalogue contributors in the earlier state and the allocation in the later state. Creating the first catalogue contributor in a namespace with no matching catalogue records still requires an independent identity witness.

On a disposable SQL Server copy using platform 8.3.27.2214, `mssql-load-extension` staged one such field on a retained adopted catalogue and `mssql-activate-staged-extension --mode exclusive` published it. All 704 existing rows kept their original payload digest, the original table was empty, SchemaStorage generation 0 remained identical, and the catalogue acquired one service record. An active export showed the new field and all retained child identities. A repeated dry run reported that the source matched the active image and there was nothing to load. This run verified SQL activation and export. Fresh platform session behavior and combined transitions with new adoptions or new types still require separate evidence.

Base relocation also checks the SQL Server security-policy catalog before staging and again under the source table lock before copying rows. It rejects bound row-level security predicates because filter predicates can hide the same rows from both the copy and its verification. The session must have database-wide visibility of security predicates before the planner can establish their absence.

## New catalogue adoption and its enumeration

The full integration update introduces the catalogue adoption and the enumeration used by its owned attribute together. In the native 8.3.27.2214 witness, DBNames allocates one `Enum` table per new owned enumeration. Enumeration values have no separate DBNames records. The table stores each descriptor UUID in the native reference byte order and uses the zero-based declaration order. Create and populate this table in the same transaction that publishes its metadata. Keep creation restricted to the measured physical layout.

The native identity map contains a reciprocal pair for the catalogue, every borrowed attribute, the borrowed tabular sections and their borrowed attributes, and the borrowed form. Derive those members from the proposed metadata and verify each base identity against the active base descriptor and its owning scope. The owned enumeration-reference attribute gets physical storage and has no entry in the borrowed identity map. Bind the chosen enumeration number to its freshly allocated DBNames entry when the enumeration is created in the same transition.

On this profile, observed catalogue contributors from different extension owners agreed on their correlation identity in both WMS and ERP. When creating a catalogue contributor, derive this value from the existing catalogue service records and refuse ambiguous or absent evidence. Preserve the existing same-owner lookup for a retained adoption. An owned non-indexed boolean item field has the `BOOLEAN` service type and a nullable logical SQL field in the native catalogue descriptor. Its supported XML filling value is `false`.

## Indexed date on a table already routed to X1

The native catalogue of batches is subordinate and already has a widened field belonging to the settings extension. The later native state preserves that field and the settings contributor. It adds a non-nullable date-time field and two ordinary unique indexes. Their keys are `OwnerID, field, ID` and `field, ID`. The service attribute is a `DATETIME` item field with its indexed flag set.

Start from the exact active extension table descriptor when a peer already routes the catalogue to X1. Preserve its existing column descriptors, indexes and all peer contributor slots. A shared native service row places the earlier extension registry order first for contributors of the same purpose. Validate that order against the active registry, then guard both the registry and the original service row again in the publication transaction. An ambiguous owner, order or service envelope stops admission. When no extension has routed the base table, use the same measured field and index shape in the original relocation plan.

This date-index route is scoped to subordinate adopted catalogues with the measured ownership layout. Ordinary configuration restructuring keeps its existing admission. Before moving rows, verify both table definitions under the source lock. SQL Server can run DDL triggers during destination creation, source removal and renaming in the publication transaction. Refuse enabled triggers for these table and index events before executing DDL. Staging checks database triggers with database metadata visibility; the transaction additionally requires visibility of server-level trigger events.

## New owned constants without data separation

The native global extension owns 33 constant tables. Each constant UUID has one `Const` and one `Fld` allocation, in that order. The native extension schema has a non-nullable value of one type and a single binary `RecordKey` with a unique clustered `ByKey` index. The witness contains exactly one row for each constant, with key `0x31`. Untouched constants show the type's empty reference, false, zero or empty string. Explicit application settings are stored as values after activation.

Only admit initial creation of non-separated owned constants with the measured primitive or reference types. Resolve referenced table identity through the normal metadata type resolver. Create their tables, insert the initial row, and publish the allocated names in the same transaction. Existing constants keep their values and are outside this transition.

## Owned string on an adopted document already routed to X1

The active WMS contains a shorter document field descriptor for an owned reference introduced by a peer extension. The native later WMS uses the same descriptor class and correlation for an owned variable-length string on a different document and under a different extension registry ID. The extended descriptor class used for existing typed fields carries a different correlation and is excluded from this lookup.

Resolve the correlation from the short descriptor class in the active scoped service rows. Resolve the source document, field and owners from their actual identities. Merge the new owner into the existing document service record by registry order and keep existing contributor blocks intact. Use the active X1 descriptor as the physical source, including the peer's additions, and guard the original schema and data during publication. Missing or conflicting reference evidence must stop the update before staging.

On a disposable copy with both contributions, applying the ready binary through the platform kept 565 document rows. It added the string between the unchanged base fields and the peer's reference field because the new contributor has the earlier registry order. Validate the active column suffix against the original service record and use the merged contributor order to place the new field without changing the order of any prior field.
