# Prepare a main configuration in file object storage

## Why

A new 8.5.4 file database reads its main configuration from a generation.
Writing classic CONFIGSAVE rows alone leaves that generation unchanged (#1649).

## What changes

Add one file write session operation for a complete main configuration.
Publish the missing objects, prepared generation, main reference and version
marker together. Command routing, reset and apply remain separate work.
