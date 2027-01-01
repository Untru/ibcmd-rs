# Append rows to existing file tables

## Why

Preparing a configuration can add a few rows to a table with nearly a gigabyte
of binary values (#1649). Replacing the table materializes those old values
and rebuilds every index.

## What changes

Add an append mutation to the file write session. Reuse free slots, extend
objects as needed and update the affected index paths. Admit the measured
colon weight for ordinary indexed text in ru_RU and en_US. Small tables can
still use whole-table replacement in the same publication.
