# Stream large binary templates in CF bootstrap

## Why

Ordinary configuration XML bootstrap rejects any per-file budget above 256 MiB
before inspecting the tree. A supported BinaryData template one byte larger
cannot be built, even with sufficient total budget (#1368).

## What changes

- Honor a larger explicit per-file budget for binary template bodies.
- Keep the existing defaults, aggregate budget and other source limits.
- Stream the oversized bodies through compilation, writing and verification.
