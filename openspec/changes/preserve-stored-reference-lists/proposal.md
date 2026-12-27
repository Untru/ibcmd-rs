# Preserve list identities through projection

## Why

An unresolved FunctionalOption.Content member can reach XML as a raw UUID.
Manual name substitution also couples a stored list to one output (#1480).

## What changes

Keep typed list entries in source order and resolve names from the completed
index before publishing the selected descriptors.
