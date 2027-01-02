# Apply common module edits in a separated File database

## Why

#1614 reports a refused main configuration update after a successful single-module import. A restored File database with configuration extension separation can have four empty registries with additional columns and indexes.

## What changes

Recognize the measured empty registry layout for an existing common module edit. Keep the existing admission rules for first publication, recovery and other transitions. Explain the supported shape on refusal.
