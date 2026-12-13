# Plan indexed dimensions on new extension registers

## Why

Issue #1067 reaches MSSQL schema planning after XML readback. A new independent
information register has a dimension indexed separately from its primary key.
Publishing the existing single-index shape would omit a required key.

## What changes

On the measured 8.3.27.2214 route, allocate the dimension's numbered ByDims
identity and materialize its key in both the schema and SQL. Keep unmeasured
modes and edits to existing keys closed. Use the public extension transitions
for both positive and rejection tests.
