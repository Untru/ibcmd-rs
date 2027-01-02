# Account for every CF export row

## Why

In #1650 the default export left owned templates and queue modules out of the
source tree. Its opaque count mixed these losses with service records, and the
writer silently skipped an incomplete ConfigDumpInfo.xml.

## What changes

Require an output, a specific reason why native export produces no file, or
a reported failure for each declared source. Warn about unknown rows. Require a complete inventory for
ordinary configuration snapshots. Keep the stricter opaque policy available.
