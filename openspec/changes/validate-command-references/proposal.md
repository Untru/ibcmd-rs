# Validate stored command references

## Why

A command can precede its group or picture. Physical decoding preserves unknown
UUIDs, so existence and target kind require the completed name index (#1474).

## What changes

Add a standalone validation boundary to ibcmd-metadata-model. Collect typed
diagnostics before publication. Wiring the dispatcher follows command support
in #1466 and is outside this change.
