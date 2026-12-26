# Apply two Catalog property changes after a full File import

## Why

In [#1513](https://github.com/Untru/ibcmd-rs/issues/1513), all six imports
staged the requested value. None reached the active configuration. On
8.3.27.2214 and 8.5.1.1529 the schema and allocation numbers disagreed.
8.5.1.1150 stopped at the build check. Both failures precede the decision
about how to store the edited Catalog.

## What changes

- Establish a consistent File schema and DBNames mapping at creation and
  after first apply. Identify the table and both numbers on a real mismatch.
- Evaluate `CodeLength` 9 to 11 and `LevelCount` 2 to 3 separately on a
  retained Catalog. Apply each measured transition under the File lock,
  preserving existing data. Refuse an unproven transition before writing.
- Verify the active configuration, pending rows, data and repeat apply
  separately for each property on all three builds. Record any limitations.

This change covers whole-tree imports into existing File infobases. The flag
changes in #1511 and #1512 and the SQL backends are outside its scope.
