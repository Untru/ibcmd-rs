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

Both sources need a versions inventory covering every object and external
file. Individual UUIDs cannot reveal a missing file. On a CF load check any
supplied UUID against the inventory and build the versions tree from that
inventory. Neither the inventory itself nor deletion records enter the tree.

Read CONFIGSAVE.version under the lock. Check the incoming version before
creating the database copy. A one-pass producer can send version last.
Spool only the compressed prefix, retaining its names, lengths and UUIDs.
Above one batch the prefix uses an anonymous temporary file. Sending version
first avoids this extra I/O.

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
On a new database reset also retained the original 80327 marker. A reset
alone therefore cannot be relied on to clear a conflict. Native export,
check and apply accepted altered or absent markers, but these experiments
did not measure what native import writes. The marker also guards against
opening the preparation with an older platform.

After conversion the native import increased CONFIGSAVE from 11 to 12 rows.
Append the missing marker without loading the old values. On a fresh table
initialize the reserved record with the normal CONFIG defaults.

Refuse other combinations before copying. To check on the platform, record
CONFIGSAVE rows, marker bytes and timestamps before and after each operation,
including the result after reset, and check older-platform refusal.

- Import into an empty object store with a classic format 216 preparation
  from ibcmd-rs or 8.5.1. Check which of the twelve rows survive.
- Change XML mode from 80327 to 80501 or 80504 before apply and back.
- Load a CF and then import XML before apply, and repeat in reverse order.
- Load a CF over an applied 80504 database. Also measure initial CF loads
  in 80308, 80501 and 80504, and XML imports in 80308 and 80501 over 80504.

## Inline sizes

Native 8.5.4 stored a single inline object of about 60.8 MB. The largest
synthetic pair measured exactly was 29,734,093 bytes PACKED and 40,000,850
bytes UNPACKED. Classic CONFIG values reached 60,822,647 bytes raw DEFLATE
and 86,663,587 bytes inflated, on different rows. Raw DEFLATE length is
distinct from the length of a framed zlib object.

PACKED and UNPACKED are N20 fields. The inline DATA reference has a u32
length. Apply the shared storage payload limit independently to the zlib
stream and the unframed body, with the session's cumulative read limits
and the existing page allocation checks. Sample sizes do not set limits.

To check on the platform, measure exact native sizes for the larger sample,
objects above 60.8 MB packed and bodies of 86,663,587 bytes and larger.
Check block storage, peak memory, native export, check and apply after a
write and a repeated write. The block threshold remains unknown.

## Command publication

Use the session descriptor for storage selection and both head reads.
Keep full-tree planning separate from selected-file staging. Only the
object writer interprets the complete stage as a generation. Its reported
counts describe physical CONFIGSAVE records, including retained rows.

For first apply in modes 80327 and 80501, project the complete main tree
into the existing first-publication planner. Commit its schema, data and
service mutations together with removal of db:head. A surviving main:head
no longer selects the store. Applied object schema and secondary-info
writes have no measured layout. Refuse them before publication. Reset
changes only the main reference and preserves even the old marker dates.

The saved 8.5.4.2145 synthetic XML snapshots for both classic modes
show format 216 with no features in config/version. For XML mode 80501
select 216 before stage verification even though the archive compiler
normally emits 217. The corresponding applied CONFIG.versions contains
fresh v4 UUIDs for the unnamed generation and versions itself, nil UUIDs
for root and version, and the file identities projected from the tree.
The 80327 CF preparation carries explicit file UUIDs. A surviving classic
preparation on an empty template, including combined creation, still uses
its original exact CONFIGSAVE receipt.
