# Import edits to existing Catalog attribute types

## Why

#1616 reproduces a File import refusal after a string length change or a type change. The retained descriptor path only patches child headers. Its mandatory export therefore disagrees with the source.

## What changes

Use the shared attribute codec for supported edits to existing inline Catalog attributes. Preserve unrelated storage and the complete export verification. Keep structural apply separate.
