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
new recovery protocol. Check staged pages against the copy before publication.
A local edit assumes a consistent source outside its paths. Full logical
verification belongs in the reader comparisons. Updating a key in place
would also need deletion and rebalancing, so use replacement for small tables.
