# Retained Role Rights publication with assigned users (#817)

Treat a change of a complete existing Rights body separately from Role
membership and default-role migrations. The selected route requires the
complete raw and effective descriptor graph, unchanged owner UUIDs, names,
descriptors, registry headers and ordered default-role membership. Every
modified root leaf must be an existing Role with a changed Rights body. An
optional Rights body may be created or consumed only when the complete
physical added/removed row sets exactly equal the typed body membership
delta of those retained Roles. No unrelated membership, descriptor,
extension or restructuring transition is admitted by this proof.

The four user-security relations are bound to their measured ordered column
censuses under the actual backend's exclusive lock. File publishes only its
proven configuration-service mutations against the held complete image;
PostgreSQL already holds the full nonservice table definitions and exact row
digests through publication and precommit verification. SQL Server binds
unfiltered visible tables and locks all their rows. Its ordinary publication
transaction computes the complete typed row multiset before and after the
write, and checks each byte-sensitive digest and count alongside the full
physical catalog identity. The comparison lives entirely inside the
transaction; no user's record or digest is returned to the client, embedded
in a recovery script, or written in a receipt. Unknown relation definitions,
masking, unrepresented physical behaviors or changed rows cause rollback.

Independently verify actual effective Rights with the platform application
runtime using newly created synthetic principals in disposable bases. The
own executable performs every create, import, export and apply operation;
the application runtime only provisions those principals through its
ordinary public API and authenticates the synthetic viewer. Verify positive,
negative and inverse Read/View behavior along with unchanged security records,
unrelated data, metadata identities, canonical XML and repeat apply. Do not
extract, interpret or rewrite the stored user credential payloads.

For optional Rights membership controls, retain an independent client-access
Role that has no grant to the catalog being tested. A normally provisioned
synthetic viewer has both the unchanged client-access Role and the Role
whose optional Rights body is published. Thus it can log in and observe
the catalog permissions before removal, after removal and after restoration
without any bypass or alteration of existing user assignments. The body
identity is the only allowed ConfigDumpInfo membership delta; the inverse
must recover the original identity. The distinction is important: a user
whose only client-access permission was removed cannot serve as the runtime
permission observer.

Evidence remains distinct from implementation: the no-user membership
matrix and retained assigned-user Rights edit do not themselves prove
assigned-user optional body runtime parity. The new control must run on
both supported profiles and each backend before that parity is asserted.

Assignments affected by removed/replaced Role identities and default-role
changes remain separate security transitions. The complete locked empty
security proof continues to be required for those unclassified cases.

The no-user lifecycle matrix proves registry/default metadata and physical
body generation only. It does not establish how an assigned user's role
membership, role identifiers or defaults are migrated when a Role is removed,
introduced, renamed or replaced, or default order/content changes. A valid
synthetic credential and ordinary application API are required to observe
the pre/post assignment and effective permission census for each of these
cases. Until such evidence exists, an occupied security census must fail
closed, even for a configuration which appears to add a previously unseen
Role. The configuration graph alone is not a census of stored assignments.
