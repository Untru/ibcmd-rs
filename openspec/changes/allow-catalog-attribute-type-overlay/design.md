# Design

Resolve direct attributes by UUID in the Catalog attribute collection. Retain the stored record as the preimage. Limit the overlay to the declared type and matching fill value. Rebuilding the whole owner would risk unrelated fields and unnamed data. Skipping verification would risk reporting a successful import of the previous type.

Scope excludes extensions, table section attributes and structural publication. Unsupported edits must keep the original file and backup intact.
