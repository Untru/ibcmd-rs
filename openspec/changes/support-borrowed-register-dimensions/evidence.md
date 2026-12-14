# MSSQL update evidence for #1116

The regression uses the pinned 1c-fixtures report trials, control-extension
and 1116-sparse. Before the change the planner refused the register as an
adoption with fields. Both XML 2.20 and 2.21 now have a regression test.

## Test setup

Two fresh disposable MSSQL databases were created with ibcmd-rs from
register_base, applied and exported back. Each test used the matching 1C
server build and a separate RAS registration checked against the exact SQL
target. Only ibcmd-rs converted, compiled, loaded and exported sources.

The starting installation was synthetic. We seeded the code-only control
extension from its three packed CFE rows keyed by SHA-1, with the public
#578 registry envelope pointing at the new manifest, the fixture name and
version 1.0.0.2. We used the empty schema and empty system names from the
identity plan test. No adopted register map existed. The initial active
extension exported successfully. This tests an existing extension update.
First installation (#840) is separate.

## Observations

- Wrong owner UUID and a dimension length change from 50 to 75 were both
  refused before staging. The eight table snapshots stayed identical.
- Full mssql-load-extension --dry-run of 1.0.0.3 left the same snapshots.
  Stage changed only ConfigCASSave. Exclusive activation preview left
  that stage intact. The test closed only its own idle SQL connections
  before exclusive activation.
- After activation only ConfigCAS, _ExtensionsInfo and _ExtensionsRestruct
  differed from the initial snapshot. ConfigCASSave, SchemaStorage, Params,
  Config and ConfigSave were unchanged. Both register and dimension were
  present in both directions in the service mapping.
- Staged and active register XML matched byte for byte. The sparse source
  had no generated types. The result had all seven. Repeating the same
  named import returned the existing no-changes diagnostic (exit 1), left
  all eight tables unchanged and preserved the register bytes. Updating
  Version to 1.0.0.4 using the exported explicit types and activating
  again preserved exactly the same register bytes.

Candidate debug binary SHA-256: d6c1ad425741a27db00b0a7af3b93d47f8c84a3d70e5ca79d78c0ff74f60db44.

| Build | Register XML SHA-256 across all four exports | Removed SQL bytes | Removed scratch bytes |
| --- | --- | ---: | ---: |
| 8.3.27.2214 | d069d34455995607eaa600e4b5137aef370ac22c229dbd597769ef9e52f8c914 | 16777216 | 320896 |
| 8.5.1.1150 | c9ab315c32fcf306ec3817233d62f6da52666d211c661a64021e13c08f4bed1e | 16777216 | 323401 |

Both registrations, disposable logins, databases, SQL files and scratch
directories were removed and verified absent. No platform ibcmd was used.
