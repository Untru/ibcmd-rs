# Preparing a generation

Use the locked database and the existing private copy and recovery protocol.
Append missing objects in bounded batches on that copy. Replacing the whole
table would materialize historical values. Retain the OID inventory, names
and tree entries, and verify reused objects against their framed content.
A known prepared generation keeps its original commit, including its parent.

The reader and writer select storage from the same CONFIG.version lookup.
After classic apply the object tables can survive, and even two valid heads
cannot override classic selection. Require active object storage and both
heads under the write lock before consuming the input stream.

An import needs a versions inventory covering every object and external file.
A CF load can supply per-file UUIDs instead. Only a CF load creates the
versions tree. Neither the inventory itself nor deletion records enter it.

## Marker evidence

Keep the original config/version blob. The 8.5.4.2145 snapshots for #1649
give these CONFIGSAVE.version modes. The numbers describe configuration
compatibility on that platform.

| Operation | CONFIG.version mode | Incoming mode | Marker mode |
| --- | --- | --- | --- |
| Import | absent | 80308, 80327, 80501 or 80504 | incoming mode |
| CF load | absent | 80327 | 80504 |
| Import | 80504 | 80504 or 80327 | 80504 |

The 80504 input blob carries the object feature in format 217. In the
other three inputs the feature list is empty. The 80327 import after reset
retained the 80504 marker and both timestamps. The prototype also passed
native export, check and apply with that marker over an applied 80504 base.
Other combinations and transitions to a different existing marker remain
unverified and are refused.

After conversion the native import increased CONFIGSAVE from 11 to 12 rows.
Append the missing marker without loading the old values. On a fresh table
initialize the reserved record with the normal CONFIG defaults.

## Inline sizes

The largest exactly measured inline sample had PACKED 29,734,093 bytes
and UNPACKED 40,000,850 bytes. Bound the zlib stream and the unframed body
separately. A larger reported sample has only a rounded size, so the writer
can refuse values the platform accepts. The block threshold remains unknown.
