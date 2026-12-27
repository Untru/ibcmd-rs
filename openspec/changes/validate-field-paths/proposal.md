# Validate field paths against their owners

## Why

In #1482 a field UUID on another descriptor can appear in InputByString. A link whose two UUIDs name different sections can change section when projected back to XML.

## What changes

Retain ordered field segments until the owner and child index is available. Check local fields and characteristic sources, preserving supported external data paths.
