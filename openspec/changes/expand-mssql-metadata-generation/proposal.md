# Expand MSSQL metadata generation switching

## Why

#345 covers updates to the bodies of existing modules, forms, and templates.
Payload decoding and owner binding are available for more body families than
the online publication gate currently admits. The stage also has a fixed
128-row limit that excludes larger body-only updates.

## What changes

- Admit existing body roles after proving their stored ownership and activation
  against a native control.
- Extend the shared row budget to a measured larger stage while retaining the
  per-row, aggregate-byte, and owner-graph bounds.
- Retain exact admission, compare-and-swap, recovery, and refusal semantics for
  online, live, and worker publication.
