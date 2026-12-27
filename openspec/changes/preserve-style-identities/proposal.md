# Preserve physical style identities
## Why
A name lookup during decoding loses the distinction between built-in codes
and UUID references with the same spelling (#1477, #1466).
## What changes
Decode StyleItem and PaletteColor once. Resolve typed identities only when
projecting XML or EDT. Remove the provisional name and deferred UUID capture.
