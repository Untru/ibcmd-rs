# Rebuild managed form rows from complete XML

## Why

A range edit can leave omitted properties in storage or drop an edit that
has no corresponding range. Issue #1646 brings offline row replacement in
line with the whole-form writer used by CF overlay.

## What changes

- Accept an optional `--base-cf FILE` on `rows overlay` for configuration
  references and stored pictures. Preserve the selected row's module.
- Compare the complete export first. Rebuild changed forms and verify the
  result before publishing the one-row delta.
- Keep the reason for an import refusal. Resolve missing metadata from the
  supplied bindings even when the compiler reads a held tree.
