# Prepared main configuration reset (#876)

Discard the complete ordinary ConfigSave stage only. This is neither
configuration publication nor repair. An empty stage is a checked no-op.
Unclassified active generations, interrupted operations, incomplete native
version inventories, unresolved physical parts or deletion side effects
are refused before durable mutation.

A complete same-generation stage is still discardable: applying it would
reuse the active generation, but reset never publishes any generation.
Keep the existing apply admission untouched and share the checked physical
snapshot separately.

Use the existing descriptor-bound File writer and the shared core snapshot
adapters. A reset must bind active and staged physical names, parts, byte
lengths, timestamps and attributes, plus the retained schema/service
preimages. The SQL mechanisms acquire the complete core locks, check their
input and the exact retained output before COMMIT, and roll back on refusal.
Only ConfigSave is deleted; other relations are neither rewritten nor used
to invent any state. Unclassified physical callbacks/cascades are refused.

This is local main configuration reset, using own storage APIs and normal
SQL authentication. Remote, managed, extension and platform-authenticated
operations remain refused. No licensing, identity, rights or security
records are modified.
