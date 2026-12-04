# Context for external extension references

## Why

An extension may refer to generated types of the configuration it extends even when those types are not adopted. Native CFE storage retains their UUIDs, not their names. #577 found that a source-only build could neither compile symbolic external references nor export their native symbolic fill values without the matching configuration.

## What changes

- `cf bootstrap`, `cf export` and `cf load` accept `--base-source <dir>` for extensions. It supplies a read-only XML dump of the main configuration; it does not add the main configuration's rows to the CFE.
- Resolve metadata types and design-time references against that context after checking the extension's own index. The standalone UUID representation remains available when the context is unavailable.
- Resolve QName text in type descriptions by its XML namespace rather than one lexical prefix.
