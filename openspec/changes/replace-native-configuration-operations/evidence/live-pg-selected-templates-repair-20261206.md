# Live PostgreSQL selected scalar template bodies and healthy repair

Exact integrated source `a97f7c3faf3078196eec8f776ade376b537cd73c`,
own binary SHA-256 `2474d5caccbfb6a85de0132864dd1526363a25456b45fa8366f674664666b555`,
132,270,080 bytes, built with `cargo build --locked -p ibcmd-rs --bin ibcmd-rs
--no-default-features`. PostgreSQL 18.1, local authorized direct connection,
candidate PATH empty and isolated settings. No platform executable or native
source load/export. All input is from the compact public clean-room recipe.
Combined PG protocol regression including #884 and #913 passed 5/5
integration test functions (including the multiple profile/receipt coordinates).

| Profile | Initial XML → apply → CF/new DB | Healthy repair, prepared and settled | Selected ordinary text/binary/empty bodies | Reset and repeat |
| --- | --- | --- | --- | --- |
| 8.3.27.2214 | PASS exact 15 files | PASS exact preimage and generation | PASS 9 stage rows, 3 changed paths | PASS |
| 8.5.1.1529 | PASS exact 15 files | PASS exact preimage and generation | PASS 9 stage rows, 3 changed paths | PASS |

Each cell creates two independent disposable databases. Own initial XML import,
staged export, healthy `repair`, apply, active export, active CF save, separate
CF `create --load --apply` and readback compare all 15 paths byte-for-byte
except generated ConfigDumpInfo generation. Config/ConfigSave/Params 17/0/23.
The prepared and settled healthy `repair` commands each return success and
preserve the exact tested storage fingerprint; this is a regression control
for #884, **not** evidence of actual interrupted/pending SQL recovery.

On the first own-created database, add one independent synthetic document
record in the measured six-column ordinary relation. Preserve its exact SQL
fingerprint. Stage only the three CommonTemplate payload paths (text changed,
binary→empty, empty→nonempty); supply unchanged owner descriptors. Own
partial import creates exactly nine ConfigSave rows. Repeated import into
occupied stage refuses unchanged. Staged readback matches each authored
payload; reset restores the exact active fingerprint and generation. Repeat
import/apply, and export matches the prepared 15-file tree; precisely three
body paths changed, all other descriptors/paths are byte-identical. The
document row, Params, unrelated Files, DBSchema, SchemaStorage, column and
index census remain unchanged. The measured MobileVersions service row is
checked separately (advance if present, no invented record if absent).
ConfigSave is empty; repeat apply leaves all tested fingerprints unchanged.

This completes measured File (+ agent receipt) and live PostgreSQL selected
scalar template scope, and healthy PostgreSQL repair regression. It does not
complete arbitrary template bodies, metadata edits/deletion, MSSQL selected
stage/application, or genuine interrupted SQL repair.

Immediate cleanup receipts (all listed databases and scratch paths verified
absent; disposable DB storage sizes and scratch bytes, disk free before/after
in bytes). The first 27 run emitted all PASS assertions and cleanup, but its
outer PowerShell status was nonzero after clearing an already absent
environment variable; the exact 27 cell was independently repeated with
guarded environment cleanup and process exit 0. The password was not written
to evidence and no credential variables are retained.

| Cycle | Scratch path (absent) | Scratch bytes | DB / CF DB bytes | C free before / after | D free before / after | E free before / after | F free before / after |
| --- | --- | ---: | --- | --- | --- | --- | --- |
| PG 27 first | `F:\ibcmd-899-live-pg-27-80beb1a4eac6` | 152548655 | 10917567 / 10723855 | 24586006528 / 24585375744 | 33262780416 / 33262780416 | 270689112064 / 270705381376 | 250201763840 / 250201448448 |
| PG 85 | `F:\ibcmd-899-live-pg-85-0e0e1270d4cf` | 152555853 | 10852031 / 10707471 | 24583745536 / 24589185024 | 33262780416 / 33262780416 | 270705381376 / 270704820224 | 250200686592 / 250178322432 |
| PG 27 independent repeat | `F:\ibcmd-899-live-pg-27-55dc80f98967` | 152548694 | 10860223 / 10723855 | 24514342912 / 24587776000 | 33262780416 / 33262780416 | 270713208832 / 270729977856 | 250128125952 / 250112344064 |
