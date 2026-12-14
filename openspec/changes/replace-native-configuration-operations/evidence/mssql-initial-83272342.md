# First publication on SQL Server for the exact 8.3.27.2342 profile

The [archived 8.3.27.2342 control](../../../../docs/apply/evidence/issue409-live-current.md)
measured a newly created SQL Server database with 72 tables, IBVersion
7 and PlatformVersionReq 80313. The 35 columns of Config, ConfigSave,
ConfigCAS, ConfigCASSave and Params have canonical SHA-256
`49ab07a8ddb8c87ae1bdc47b1b5342dc2341dbf99cc777ede57ad8ec539bc0a3`.
The [archived metadata controls](../../expand-mssql-metadata-generation/evidence/mssql-2342-metadata-20261205.md)
also document application and independent SQL readback on this build.
Neither control is a fresh platform comparison for these fixtures.

The initial planner has its own capability. It verifies this exact fingerprint,
requires an empty active configuration, checks the complete staged graph
against the 8.3.27 storage model and rechecks the snapshot under lock.
An empty stage after publication can report no work. Changes to an existing
generation still require separate capabilities. The profile keeps its
experimental status. No operation substitutes another build or launches
the platform CLI.

The focused check is
`cargo test --locked -p ibcmd-mssql-live --lib sql_2342_initial`.
Before this change the capability was absent. The test requires the
initial capability and separately rejects unrestricted main writes,
general, dynamic, catalog and portable existing-module application.

## Reimport after first publication

A separate service-refresh capability accepts exactly one part each for
root, version and versions. The held snapshot must still satisfy the
portable service refresh proof, including identical root and platform
version rows, unchanged non-service versions, and fresh distinct service
generations. A changed body or descriptor cannot enter that path. The
first publication capability alone grants no refresh permission.

The regression test is
`cargo test --locked -p ibcmd-config-apply --lib sql_2342_refresh`.
