# Adding a Boolean resource to an existing MSSQL extension register

Two disposable SQL Server databases on 8.3.27.2214 used the same synthetic
Lab extension without data separation. The initial version 1.0.0.1 owned a
nonperiodic independent information register with Code (string, 10) and
Score (number, 5,0). An Enterprise session saved Code A with Score 7.
Extension installation used the platform API with a verified synthetic CFE.
Only the extension's own warning flag was off. Safe mode remained on.

## Candidate and reference

The candidate used the named extension export, import and apply commands of
`ibcmd-rs --telemetry`. In the exported 2.20 XML the version changed to
1.0.0.2 and the register gained the minimal Bonus resource from #1555 (12).
Existing identities and types stayed unchanged. Apply used
`--force --dynamic=disable`. The reference used the platform API to update
the installed extension from a CFE on the other database.

Both runs produced these non-null columns in `_InfoRg57X1`.

| Field | SQL type |
| --- | --- |
| Code | `nvarchar(10)` |
| Score | `numeric(5,0)` |
| Bonus | `binary(1)` |

For each database a new Enterprise session saw version 1.0.0.2 and read
A, 7, false, then set Bonus to true. A second new session read A, 7, true.
In the candidate, removing Score was rejected before staging. The active
state digests stayed unchanged and another new session verified the same
row and version.

This comparison covers physical columns and application behavior. The raw
CurrentSchema digests differed and ConfigCAS contained eight entries in
the candidate and seven in the reference. The cause was not established.
Both databases and their temporary clusters were removed.
