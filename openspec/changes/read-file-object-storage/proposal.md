# Read file configuration generations on 8.5.4

## Why

A file database can retain obsolete CONFIG and CONFIGSAVE rows after changing
compatibility mode. The guard in #1649 prevents a successful stale export but
also prevents access to valid configuration objects.

## What changes

Read the selected object generation through the existing file descriptor.
Expose the configuration as ordinary stored rows for export, inspection,
checking, saving and extension references. Keep mutation guards in place.
