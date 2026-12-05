# Support extension-defined type expansion

## Why

An extension can add a reference type to an adopted defined type that is used by existing stored fields. The extension update planner currently refuses this change before publication because its effects on storage and derived metadata have not been established.

## Change

Support a measured, additive expansion when the updater can prove every affected storage layout and derived cache is correctly preserved or updated. Keep rejecting all other defined-type transitions before staging or publication. Use the main configuration as context and include the dependent objects in the preflight.

## Impact

Extension import and activation, SQL restructuring, metadata and type-set caches, and regression fixtures. Existing data, unrelated extensions and the main configuration must remain intact.
