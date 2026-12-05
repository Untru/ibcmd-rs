# Update an adopted base form

## Why

An extension can contain an inherited `BaseForm` snapshot that changes when its base form evolves. The existing overlay preserves the old stored base-form body and consequently rejects a changed snapshot at round-trip verification. This prevents an otherwise valid extension update.

## Change

Support rebuilding a changed inherited base-form body for evidenced platform profiles while retaining unrelated native form data, interceptor call types, commands and event bindings. Continue refusing an edit before publication whenever the complete requested form cannot be reproduced safely.

## Impact

Offline extension overlays, database extension staging, adopted form compilation and their regression corpus. Main-configuration identity and metadata context remain authoritative.
