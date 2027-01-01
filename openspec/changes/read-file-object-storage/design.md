# File configuration objects

With the complete METADATA tables, an absent CONFIG.version or a mode
from 80503 selects objects. Keep the independent feature guard for an
older number carrying the object feature. Native 8.5.4.2145 switched
80503 to 80504 and back without rewriting CONFIG.version (#1649,
modes-854.md). The applied mode comes from db:head/config/version.
The prepared mode comes from main:head/config/version. Neither depends
on CONFIGSAVE.version, which can retain the first import's mode.

Resolve both generation references on one
locked descriptor. Compare the config subtree IDs because an applied commit
can also contain database-only trees. Do not traverse database schema links,
which can legitimately dangle on an empty database. Parent links describe
history and an intermediate apply commit can lack a generation record.
The converted sample also has initial applied generations with zero PARENTID
and no commit parent. No sampled commit combines zero PARENTID with a parent
line. Refuse that combination and report a missing nonzero parent row by ID.

Read the OID index and physical record metadata once. Follow a single DATA
chain at a time and verify the entire framed object before exposing a row.
Retain raw-deflate rows for the existing consumers. Reading the general table
as a vector would retain all historical packed objects as well.

A versions leaf holds a little-endian UUID with four zero bytes of padding.
Never look it up as a blob or recover versions from leftover CONFIG rows.
In two converted bases, all 14 native XML stamps matched these leaves.
A converted tree retained two leaves for removed files. Validate their names,
mode and padding, but project only live files. Each live file still requires
its own version when the versions tree exists.

Without a versions tree, native 8.5.4.2145 XML used the full framed blob OID
for all 16 entries across an imported and an applied configuration. Carry
those IDs alongside the rows for inventory, incremental and full export.
Include the config tree identity when caching the XML inventory.

For the UUIDs in saved .cf rows, use the conversion observed when 8.5.4.2145
applied preparations into classic CONFIG. All 24 file versions across three synthetic
transitions (80327, 80501 and a return from 80504 to 80327) matched the first
16 bytes of the corresponding framed blob OID in bytes_le order.

The classic inventory requires an unnamed UUID. Its stable local handle is
the first 16 bytes of the config tree OID. The public generation identity
always carries all 20 bytes. The native choice of archive generation UUID
on a direct save from object storage remains unverified.

The projection holds the selected raw-DEFLATE rows, fixed records, the OID
index, page map and tree inventories. File contents stream from one packed
DATA value through a 32 KiB buffer into the final row or a discard sink.
Extension references retain only descriptors and service rows. Historical
and database-only payloads are skipped.

Pending status uses indexed lookups for the commits and trees. Equal config
IDs need no file census. Different IDs require the main file names for the
logical row count. Status skips object and external bodies and version leaves.
When both heads share an empty configuration, a CONFIGSAVE versions header
signals a classic import awaiting apply. Report its physical staged row count
and warn on reads while continuing to publish the empty configuration.
