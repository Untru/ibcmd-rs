# Apply an existing CommonModule flag in a File infobase

## Why

In [#1511](https://github.com/Untru/ibcmd-rs/issues/1511), all six selected
imports prepared the requested ClientOrdinaryApplication value. All six
attempts to apply it entered structural planning and failed. Ordinary export
shows pending changes, so it cannot establish publication for #1437 or #1487.

## What changes

Publish an isolated explicit change of this flag through the existing File
transaction. Verify both directions against the active configuration on
8.3.27.2214, 8.5.1.1150 and 8.5.1.1529. Keep the existing rules for omitted
properties (#1471), structural changes and other storage backends.
