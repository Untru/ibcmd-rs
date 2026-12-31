# Preparing a generation

Use the locked database and the existing private copy and recovery protocol.
Append missing objects in bounded batches on that copy. Replacing the whole
table would materialize historical values. Retain the OID inventory, names
and tree entries, and verify reused objects against their framed content.
A known prepared generation keeps its original commit, including its parent.

The input is a stream of complete logical rows. Only a CF load carries the
per-file versions used in the versions tree. Classic service inventories
and deletion records are excluded from the tree. The version marker belongs
in CONFIGSAVE, separate from the original config/version blob.

This layer does not select a store. After classic application the object
tables can survive without a database reference. Updating those tables alone
does not make them authoritative. Callers must route by CONFIG.version.
