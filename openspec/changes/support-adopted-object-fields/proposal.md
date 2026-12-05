# Support additive fields on adopted objects

## Why

An extension update may introduce an owned attribute on an adopted catalog or document. The existing schema-transition guard correctly refuses this update because the combined database layout, data migration, and publication protocol are not yet fully evidenced.

## Change

Support additive owned fields on adopted objects only for platform profiles and object layouts backed by a controlled native before-and-after witness. Resolve the adopted object and its effective base and extension fields by identity. Preserve existing rows, references, indexes, unrelated extensions and metadata, and retain fail-closed behavior for every unmeasured transition.

## Impact

The work affects extension staging and activation, physical schema planning, name mappings, generation metadata, and rollback. A successful compile or a matching object name is not evidence that an existing database can be restructured safely.
