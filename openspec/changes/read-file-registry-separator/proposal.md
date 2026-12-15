# Read an inactive separator in the file extension registry

## Why

In #816 an applied extension cannot be exported when the demo file database carries an extra data separation pair in both extension registries.

## What Changes

Recognize the measured pair for source reads only. Preserve the refusal of live separated rows, unknown schemas, prepared generations and writes.

## Impact

The file extension reader gains a read-only profile. Native checks use VAExtension 1.29 on a restored demo database. No customer data or database files are distributed.
