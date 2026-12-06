# Design boundaries

The planner needs the exact active main configuration, the active and proposed extension images, the current database schema, and all other active extensions. Resolve the base object through its stored identity, not its presentation. Derive all table, field and type identifiers from metadata and name mappings; do not hardcode application-specific object names or physical identifiers.

A read-only comparison of related application copies indicates that an adopted catalog with an added field can use an extension-specific table containing the original columns and indexes as well as the added field. The original table was empty in the later copy. The copies have diverged since cloning, so they do not prove the exact transition or its atomicity. This observation is investigative evidence only and does not authorize publishing a schema change.

Before allowing a transition, obtain a controlled before-and-after witness for the exact platform profile and cover the complete schema and service state, including index definitions, data and reference preservation, extension mappings, schema and generation storage, dependent references, other extensions and concurrent sessions. Follow the user's requirement that any source import or export uses ibcmd-rs. A partial or ambiguous witness must keep the transition rejected before staging.

The implementation must preflight the whole transition, apply data and metadata changes atomically, validate the published state and make a repeated application a no-op. Unsupported removals, type alterations, physical drift and unknown dependency layouts remain rejected. Rollback tests must verify both metadata and user data.

## Offline descriptor prerequisite

The public adopted-document and additive-attribute fixtures reproduce the current refusal during offline CFE editing. Compiling the edited object as a new descriptor produces the new attribute, but also resets parent and retained-child values absent from the extension XML. In-place compilation must preserve those native values.

For the measured append-only shape, compile a donor descriptor against the source context. Copy the newly encoded owned attribute records into the existing descriptor's attribute collection, preserving the existing owner record, retained members and unrelated collections. Verify both attribute identity sequences and the resulting XML. Removed, reordered, or newly borrowed children are outside this compiler route. This does not establish a live physical transition.
