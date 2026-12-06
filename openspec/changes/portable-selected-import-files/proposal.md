## Why

The public selected-file import still refuses ordinary File and PostgreSQL
targets despite accepting the same selection on MSSQL. Issue #881 requires a
real sparse ConfigSave stage, not a reconstructed full tree.

## What Changes

- Use the existing native path-selection contract and exact active owner
  resolution for measured existing module selections.
- Stage only the selected compiled body, its owner and service rows, verifying
  the resulting export before publishing; no automatic apply.
- Missing selections under `--partial` remain a no-op. Unsupported shapes or
  an existing stage are refused without changing the infobase.

## Capabilities

- new: `portable-selected-import-files`
