# Measure staged and active property changes

## Why

#1487 needs comparable database evidence for #1437. A successful import
or a second export of the old source cannot establish activation.

## What changes

Run the same small public property cases on disposable File, MSSQL and
PostgreSQL databases. Keep all three platform builds separate. Compare
staged and active exports, marker, identity and refused-write snapshots.
Report unsupported steps explicitly. No engine, fixture or CI changes.
