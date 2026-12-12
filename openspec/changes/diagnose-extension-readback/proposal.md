# Diagnose refused extension updates

## Why

In #1067 a full-tree update failed with only 20 of 59 paths visible. An
operator needs to locate each mismatch without disclosing XML values.

## What changes

Report a first difference for every file rejected by extension readback.
Keep comparison and stage admission independent of diagnostics.
