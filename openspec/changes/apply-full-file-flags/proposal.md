# Apply single boolean edits from a complete File import

## Why

On an existing File database, importing a tree with one modified flag
succeeds, but applying the pending configuration fails in the structural
Catalog check. A normal export includes CONFIGSAVE and can hide this
failure. [#1512](https://github.com/Untru/ibcmd-rs/issues/1512) records
nine reproductions on three builds.

## What Changes

- Share the selected module check with full imports of one supported flag.
- Publish only the verified descriptor and version map under the File lock.
- Keep all other typed routes and their exact build constraints.

## Impact

Only existing File databases on 8.3.27.2214, 8.5.1.1150 and 8.5.1.1529.
No new commands, dependencies, SQL backend or schema changes.
