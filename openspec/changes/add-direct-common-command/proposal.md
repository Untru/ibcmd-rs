# Decode CommonCommand before name resolution

## Why

CommonCommand still defers its XML until export and stores group and picture
references as strings. This obscures identity and requires command-specific
captures in the shared deferred path (#1473, Refs #1466).

## What changes

Store the command with physical references, use the completed index at XML and
EDT boundaries and project group identity directly into the service cache.
Prepare this descriptor once in ModelExport.
