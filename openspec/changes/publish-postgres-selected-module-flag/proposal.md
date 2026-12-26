# Apply a selected module flag on PostgreSQL

## Why

A selected import of CommonModule.ClientOrdinaryApplication changes the
pending export but fails to reach the active configuration on 8.3.27.2214, 8.5.1.1150 and 8.5.1.1529.
See [#1514](https://github.com/Untru/ibcmd-rs/issues/1514).

## What Changes

Bind the measured target to the existing publication plan. Reuse the
single-flag validation from #1511 and #1512 for selected imports only.
Keep other descriptor edits subject to their own admission rules.

## Impact

No new dependencies, schema changes or CLI options. Preserve the existing
PostgreSQL transaction, registration checks and backup or recovery rules.
