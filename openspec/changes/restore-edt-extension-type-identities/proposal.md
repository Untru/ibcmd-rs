# Restore generated extension type identities omitted by EDT

## Why

A checked adopted information-register descriptor can omit all generated
type UUIDs in EDT. Its native extension uses its own stable IDs, distinct
from the corresponding types of the main configuration. A source-only CFE
builder must refuse that incomplete physical input.

## What changes

- Accept an optional previous XML export of the same extension in CFE bootstrap.
- Restore only the absent generated type identities of matching adopted registers.
- Use those identities in the source index, the native descriptor and the strict readback proof.
