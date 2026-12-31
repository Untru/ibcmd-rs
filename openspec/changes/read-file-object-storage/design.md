# File configuration objects

Use the existing storage selector. Resolve both generation references on one
locked descriptor. Compare the config subtree IDs because an applied commit
can also contain database-only trees. Do not traverse database schema links,
which can legitimately dangle on an empty database. Parent links describe
history and an intermediate apply commit can lack a generation record.

Read the OID index and physical record metadata once. Follow a single DATA
chain at a time and verify the entire framed object before exposing a row.
Retain raw-deflate rows for the existing consumers. Reading the general table
as a vector would retain all historical packed objects as well.

A versions leaf holds a little-endian UUID with four zero bytes of padding.
Never look it up as a blob or recover versions from leftover CONFIG rows.
Without a versions tree, use the conversion observed when 8.5.4.2145 applied
preparations into classic CONFIG. All 24 file versions across three synthetic
transitions (80327, 80501 and a return from 80504 to 80327) matched the first
16 bytes of the corresponding framed blob OID in bytes_le order.

The classic inventory requires an unnamed UUID. Its stable local handle is
the first 16 bytes of the config tree OID. The public generation identity
always carries all 20 bytes. The native choice of archive generation UUID
on a direct save from object storage remains unverified.

The projection holds the selected raw-DEFLATE rows, fixed records, the OID
index, page map and tree inventories. File contents stream from one packed
DATA value through a 32 KiB buffer into the final row or a discard sink.
Extension references retain only descriptors and service rows. Pending state
retains no file bodies. Historical and database-only payloads are skipped.
