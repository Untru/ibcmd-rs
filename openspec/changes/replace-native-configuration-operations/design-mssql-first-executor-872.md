# Bounded SQL Server first-publication executor (#872)

Use the reviewed shared first-publication plan only for an explicitly empty
active configuration and a complete ordinary stage. Check a declared storage
profile, retain complete row, schema, year-offset and physical catalog
preimages, and execute under the existing built-in SQL Server transaction and
application-lock mechanism. No existing-change, S1 or online admission is
weakened. An exact build evidenced for first publication only must not enable
existing-configuration, main-live or extension writes.

Check the entire preimage under the same transaction's locks, reject unresolved
extension state or unclassified physical callbacks, and create only the
admitted typed application tables and indexes. Promote the complete stage and
apply only planned service-row deltas; compare the complete resulting snapshot
and physical table structures before commit. Rehearsal executes these same
checks and rolls back. Empty-stage repeat performs no persistent mutation.

Physical admission includes the exact 34-column census and nine normalized
key rows for DBSchema, SchemaStorage and the four empty extension registries,
derived from the traced own-create DDL. This rejects unknown, missing,
computed, generated and other incompatible fields even if an observation
of an arbitrary layout remains stable. The actual catalog identity, including
physical IDs, is separately bound and checked under the publication locks.

The recovery artifact records the planned source/output and, when requested,
only the changed configuration and service preimages. Unchanged unrelated
platform rows, instance/licensing/rights and host state are not rewritten or
copied to recovery payloads. Post-commit destructive inverse publication is
not admitted: created-table ownership must be established by a separate
precommit catalog proof before emitting an executable inverse. Users needing
post-commit recovery can retain an explicit SQL backup through the existing
mechanism; transaction rollback does not depend on it.
