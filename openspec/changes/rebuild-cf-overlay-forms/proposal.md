# Rebuild edited forms in CF overlay

## Why

Range edits can retain deleted controls and silently drop new properties.
Issue #1646 needs the same result as importing a complete managed form.

## What changes

CF and CFE overlay accept a complete Form.xml. An unchanged export keeps
the packed row. Changes use the import writer and require a matching export.
Overlay selects storage for each changed form and resolves the descriptors
on demand after applying other replacements in the batch. Comparisons
treat literal LF and CRLF alike. Raw DEFLATE archives with form requests
use packed copies and version 2 of the overlay report section.
The report names layout upgrades, reset properties and handlers.
Publication requires matching embedded files and no new or
requested property omissions.
Rows overlay and the SQL fallback keep their existing contracts.
