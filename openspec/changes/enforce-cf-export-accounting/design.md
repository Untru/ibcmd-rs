# Export accounting

Compare the input roster with the writer's per-row results. Discovery indexes
alone miss exactly the descriptors and bodies the reader did not recognize.
Keep opaque as a decoder outcome so strict clients can still reject structural
records. Record the reason for each known absence separately. An unfamiliar
record cannot qualify as a known absence by its suffix or by having no route.
Warn on rows without evidence of a required output. Keep warnings opaque so
strict clients can reject them. A missing required inventory is still an error.

Use the inventory writer result for a full ordinary CF. A descriptor fragment
without snapshot service rows, a standalone CFE and external objects have no
such inventory contract. An incremental CF render carries a subset of the
bodies and updates the checked full inventory in the destination.

Refuse before replacing an existing tree or writing an index. A fresh
diagnostic export can retain useful files. Indexes made before this check can
describe incomplete exports and require a full refresh before reuse.
