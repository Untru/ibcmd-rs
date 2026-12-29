# First SQL Server extension installation

## Why

On an empty SQL Server registry both named XML import and CFE load currently
require the very registration they should prepare (#1555, item 11).

## What changes

Admit a verified first extension image on 8.3.27.2214 and activate it under
the exclusive apply guard. Keep the diagnostic read-only.
