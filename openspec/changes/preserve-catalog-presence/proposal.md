## Why

#1475 extends the #1437 presence contract to ordinary Catalog descriptors.
A missing XML property has no operation-specific default proven by a saved
pair. Inventing an editor default can silently turn omission into an edit.

## What changes

- Identify four required scalars in the Catalog schema and protect their
  presence at the Designer XML boundary.
- Verify creation, replacement and selected imports on three pinned builds,
  including zero code length with input by description.
