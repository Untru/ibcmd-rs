# Support localized MSSQL upgrades from EDT

## Why

Issue #839 documents a full EDT XML upgrade on 8.3.27.2214. The main configuration adds registers and two extension imports fail during source comparison.

## What changes

Handle the verified EDT root layout for extension import and round-trip comparison. Cover unresolved active-image records and additive main-configuration schema changes in separate small increments, with native parity evidence for each supported case.
