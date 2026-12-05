# Select the exact build's DCS empty-picture spelling (#773)

## Why

Both measured 8.5.1 builds write XML 2.21, but 1150 retains an empty
`v8ui:Picture` while 1529 writes an empty readable Picture. The exporter
currently always chooses the latter. Verified direct EDT import therefore
rejects a valid 1150 source, even when that exact platform was selected.

## What changes

- Declare the empty-picture writer policy in each supported XML 2.21 build
  profile; reject missing and unknown policy values.
- Keep the selected platform context through import compilation and staged
  export verification, and capture it in an export's row context.
- Preserve named-picture kind proofs, unknown-shape refusals and the legacy
  unprofiled API's current-readable behavior.
- Compare complete native DCS templates for explicit1150 and1529 and verify
  imports with verification enabled.

This addresses only the DCS part of #773. EDT extensions, bounded parallel
inventory, full ERP UH time/memory measurements and live PostgreSQL acceptance
remain separately tracked; this change does not close that issue.
