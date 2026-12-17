# Initial CommonModule without exchange plans

On Windows x64, 1C 8.5.1.1150 and local SQL Server 17.0.1165.4 with integrated
authentication. The disposable localhost connection trusted the self-signed
certificate in the child process only. No global trust changes.

Create a clean database per row from the same Format15 bootstrap (SHA256
`3DAAA9116E47351B84CFF0EA6484A316344BFE53456A8D1A8751F29CA27C4014`).
Use a configuration without exchange plans and an existing server CommonModule
CovTemplate returning the server session number and A. Start two thin clients
polling it once per second. Change only A to B. With ibcmd-rs import
`config import files --partial` including both CommonModules/CovTemplate.xml
and CommonModules/CovTemplate/Ext/Module.bsl. Apply with
`--dynamic=force --session-terminate=disable --force` and start a third client.
Record server session, value and time per call. Check RAC session and process
licenses before and after (HASP for each client and rphost). Stop clients and
unregister the disposable database after export. Native means platform ibcmd.

| Create | Apply | Apply ms | Three clients overlap ms | Samples A/A/B | Max gap ms |
| --- | --- | ---: | ---: | --- | ---: |
| Native | Native | 6217 | 16741 | 53/50/23 | 1206 |
| Rust | Native | 4269 | 21435 | 60/48/27 | 1123 |
| Rust | Rust | 601 | 6131 | 35/28/13 | 1183 |
| Native | Rust | 989 | 6889 | 183/30/13 | 1162 |

Each client retained one server session and one value across all its samples.
No mixed reads observed. Single runs do not establish throughput. Config grew
from 8 to 12 rows, with three aliases matching staged payloads and physical
headers plus the 45-byte DynamicallyUpdated marker. ConfigSave went from 5
to 0, ConfigCAS and ConfigCASSave stayed empty. Params gained the 82-byte
old/new generation marker. MobileVersions.dat changed. Native also refreshed
two .ui caches and, on Rust create, locale.inf and ibparams.inf. Rust left
those ancillary caches alone. Both Rust re-exports matched the edited module
by SHA256. These observations cover neither full cache parity nor automated
LIVE/WORKER lifecycle or repeated publication.

## Refusal controls

At c811e9af8 a body-only import (four rows) failed the cohort check. Including
the unchanged descriptor (five rows) failed registration checks. Active Config
stayed unchanged, no markers appeared and all clients read A. The five staged
rows were preserved. The four-row route remains unsupported.

On the clean Rust-created database exercise the same catalog predicate as
the planner in rolled-back transactions. Confirm the administrator positive
control, then impersonate a database user without login and revert. Separately
create only dbo._ConfigChngR, only dbo._ConfigChngR_ExtProps or dbo._Node123
(one integer column each). Each of these four cases returned false. After a
positive check introduce dbo._Node190 before the transactional recheck.
The guard threw 57318. These were isolated SQL predicate tests. Rust unit tests
cover missing, duplicate and populated collections, descriptor drift, CommonForm
and the existing three-node registration requirement.
