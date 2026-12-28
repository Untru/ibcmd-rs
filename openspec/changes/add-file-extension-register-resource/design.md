# Design

Use the existing private source copy and overlay proof at import and reconstruct
the same proof from the held active and prepared CAS archives at apply. Restrict
this transition to the measured File profile without data separation. Check
the old storage identity, field set and keys before migration. A matching
object name alone cannot establish which old rows to migrate.

Reuse the File writer snapshot, private postimage checks, backup and atomic
replacement. Publishing schema and content in separate steps could expose
incompatible metadata to a new session. Preserve row values and key order,
assigning false to each added Boolean cell. Refuse unclassified structural
changes and mismatched preimages before publication.
