# Preserve compatibility when updating an installed SQL extension

## Why
A supported 8.3.27.2214 server stores existing extensions with compatibility 8.3.22.
The CAS reader rejects their 80322 manifest before it can compare the proposed edit.

## What changes
Use one compatibility rule for the 8.3.27 SQL extension codec and the applicable
build profiles. Preserve the installed identity, including feature UUIDs.
Keep the platform floor, schema transition checks and other builds' restrictions.
