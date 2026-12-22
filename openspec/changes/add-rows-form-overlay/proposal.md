# Apply managed form edits to offline Config rows

## Why

Rebuilding an empty stage can replace stored service fields even when Designer
XML is unchanged. Issue #1449 needs the same native patch as CF overlay without
constructing a CF or connecting to a database.

## What changes

Add `rows overlay --rows-dir DIR --form-xml UUID.0=FILE --rows-out NEW --platform VERSION`.
The output is one packed replacement row. The original directory and the
comparison semantics of `audit-empty-stage` remain unchanged.
