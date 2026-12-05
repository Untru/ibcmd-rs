# Preserve extension data when exposing base metadata

## Why

The MSSQL updater can widen an adopted defined type with an extension-owned catalogue reference. Two other transitions block complete deployments. An integration extension can add a base catalogue to a type it owns, and an update can adopt additional base objects while adding its own configuration data. Both transitions need a verified layout and a safe publication plan.

## What changes

- Support additive catalogue references and object types in retained extension-owned defined types when every stored and event dependency has a measured representation.
- Preserve existing change-registration queues when a catalogue is added to a retained exchange plan.
- Resolve newly adopted descriptors against the active main configuration. Treat additions with no storage and additions of persistent fields as different schema changes.
- Reuse guarded extension publication and verify the whole update, including changes that combine adoption and new own objects.
