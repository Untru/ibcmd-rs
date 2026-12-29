# Add a resource to a File extension register

## Why

Issue #1555 (13) requires an existing extension to grow a populated register.
A root and module overlay cannot migrate stored records.

## What changes

Allow a named XML update of an existing local extension on File 8.3.27.2214
to append a Boolean resource to an owned independent nonperiodic information
register. Bind the prepared body to the old metadata and the physical table
and publish the migrated data and active extension in one replacement.
