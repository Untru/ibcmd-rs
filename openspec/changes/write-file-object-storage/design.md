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

Native ibcmd 8.5.4.2145 on a synthetic file database (#1649, modes-854.md)
packed Version8_A_B as 80000 + 100*A + B. Version8_1 maps to 1,
Version8_2_13 to 2, Version8_2_16 to 80214 and DontUse to 80308.
The last two export as Version8_2_16 and Version8_3_8 respectively,
including inputs Version8_2_14 and DontUse. These are configuration
settings on the current platform. They do not select old platform layouts.

The 27 modes from 8.3.1 through 8.3.27, additional unlisted modes such as
8.4.1, and 8.5.1 through 8.5.5 establish the following boundary. Below
80503 the configuration blob uses 216 with no features. From 80503 it
uses 217 with feature 3b294bed-fed0-4338-ba85-4a9e4d03f4ed. The platform
accepted 80505 for import only. It accepted mode 1 with OrdinaryApplication
and refused apply. Refuse unsupported payloads before publication.

In object storage, CONFIGSAVE.version always uses 217 and the same feature.
XML import creates it with the incoming mode only when absent. Twelve pairs
and six chains show that a later import retains the first marker. Reset
also retains the timestamps. Read the preparation from main:head even if
its mode differs from that marker. The separate initial CF load snapshot
has a marker of 80504 for a configuration in mode 80327. If there is
no marker, accept only that initial CF case until other combinations are
measured. With a valid marker, retain it and replace the main tree,
including the CF versions tree. Refuse modes above 80505 in file staging.

A classic import replaces CONFIGSAVE, including version in the incoming
configuration format. A subsequent classic import replaces it again.
After conversion to objects eleven old rows survived in each classic
table. Append a missing marker without loading these old values. On a
fresh table initialize the reserved record with the normal CONFIG defaults.
A hidden classic preparation on a new template remains a separate case.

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

For first apply in an applicable mode below 80503, project the main tree
into the existing first-publication planner. Commit its schema, data and
service mutations together with removal of db:head. A surviving main:head
no longer selects the store. Applied object schema and secondary-info
writes have no measured layout. Refuse them before publication. Reset
changes only the main reference and preserves even the old marker dates.

The classic publication planner remains responsible for schema admission.
A switch from an already applied object generation to classic also removes
db:head natively, but reconstructing the active schema and secondary-info
is unmeasured. A transition into objects must publish those trees together
with the references. Refuse these applies before any physical mutation.

Normalize the featureless 80501 archive spelling to 216 for file staging
on 8.5.4. The measured applied CONFIG.versions contains fresh v4 UUIDs for
the unnamed generation and versions itself, nil UUIDs for root and version,
and the file identities projected from the tree. A surviving classic
preparation on an empty template, including combined creation, still uses
its original exact CONFIGSAVE receipt.
