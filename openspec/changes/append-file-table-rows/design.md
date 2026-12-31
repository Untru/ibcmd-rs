# Page updates in one write session

Plan the batch against the locked file before creating the work copy. Keep
changed logical pages in memory, including new blob blocks. This costs space
proportional to the inserted data, changed paths and allocation metadata.
Use record zero and the free chain to count live records. Report the byte
contribution of the new rows since computing a total would require reading
existing variable-length data.

Sort incoming keys with physical record numbers as tie breakers. Route a
batch by child maxima, merge each affected leaf once, propagate changed
maxima and splits, and repair sibling links. Check unique keys independently
of record numbers. Reuse the writer's compression and page occupancy rules.

The existing copy, ownership checks, comparison of untouched pages, backup
and rename still incur file-wide I/O. In-place publication would require a
new recovery protocol. Check staged pages against the copy. Before publication,
read back the assigned record numbers and compare their values, streaming
only the inserted blob chains. Derive keys from the stored records and walk
each index from its descriptor through the child maxima to the matching
key and record number. A local edit assumes a consistent source outside
these paths. Updating a key in place would also need deletion and
rebalancing, so use replacement for small tables.

In all 25 measured two-level objects, the word at offset 12 matched the
number of runs of consecutive FAT pages in header order. Only five matched
the FAT page count. The samples cannot distinguish runs from separate
allocation events.
This writer allocates data pages before each new group of FAT pages, so
each group starts a new run. Refuse an unfamiliar header or nonzero unused
FAT entries before changing an allocation map. Accept the FAT page count,
which earlier versions of this writer stored, and replace it on the next write.
