# Retained Catalog text template body omission on MSSQL

The archived implementation and live matrix in #821 cover body omissions
for existing owned templates. Transfer the independently held Catalog
TextDocument case first. Preserve the ordinary source comparison, SQL
publication transaction and rollback capture. Use the source comparison to bind
the omission to the exact retained Catalog and Template metadata. Use the
active internal owner declaration and exact version-list difference to validate
the durable stage before apply; a deleted name alone is insufficient.
The SQL executor derives the preimage from the held main configuration and
checks it before the write. The portable publication renders the exact active
row removal, preserves application tables and schema, and retains the prior
body in the existing changed-preimage artifact.

The archived matrix used both 8.3.27.2214 and 8.5.1.1529 and covered the
forward omission and restoration. This change transfers omission. Restoration
and the remaining template classes can be verified as separate stage shapes.
The current target evidence will come from small disposable SQL Server
infobases and the own CLI on both profiles.

Historical source: 9a589e2557121cc75e9fd33ccf239a562d4e8272 and
3be9c81357aa04ab6f1b30f3e50cefb0db41ff50 in #821.
