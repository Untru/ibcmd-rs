# Validate stored service references before export

## Why
Resolving service names while reading rows loses storage identity and makes
errors depend on preparation order (#1478, #1466).

## What changes
Keep handler module UUIDs, ordered package representations and bot pictures
through storage round trips. Validate selected references with the full index.
