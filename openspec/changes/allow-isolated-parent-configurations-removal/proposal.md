# Account for a removed configuration support marker

## Why

A full CF load can remove the no-supplier ParentConfigurations record while
retaining its configuration. The SQL Server apply rejects this as an
unclassified retained body (#1179).

## What changes

Recognize only an isolated physical deletion of the measured no-supplier
marker on 8.3.27. Keep CF staging and unrelated deletion rules unchanged.
