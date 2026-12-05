# MSSQL metadata generation controls on 8.3.27.2342

The controls used БСП 3.1.11.309 (XML 2.20) on SQL Server 17.0.1155.3.
Each side started from a disposable copy of the same native baseline. Both
thin clients and the server worker held HASP licenses according to the
cluster inventory.

The native route used `ibcmd infobase config import files --partial`.
The candidate route used `ibcmd-rs infobase config import` for the template
and catalog-form cases. The native tool staged the same source on each side
for the 509-row boundary. Both routes used
`infobase config apply --force --dynamic=force --session-terminate=disable`
while the first client remained connected. The probe checked the session
number and sampled the result again after the second client connected.

| Case | Native stage | Candidate stage | Native apply | Candidate apply |
|---|---:|---:|---:|---:|
| Text, spreadsheet and HTML templates | 9 rows | 6 rows | 7,497 ms | 7,121 ms |
| Seven common templates and one nested DCS template | 19 rows | 11 rows | 7,414 ms | 6,806 ms |
| Six module bodies and a graphical template | 32 rows | 16 rows | 19,088 ms | 3,363 ms |
| Nested command, HTTP and web services, recalculation, and two register managers | 37 rows | 10 rows | 27,026 ms | 7,209 ms |
| Two configuration modules and one sequence module | 9,565 rows | 6 rows | 46,944 ms | 2,482 ms |
| Existing managed catalog form | 5 rows | 4 rows | 7,719 ms | 6,947 ms |
| Managed forms of all 16 typed owner classes | 16 changed form bodies | 20 rows | 17,604 ms | 8,935 ms |
| 253 existing common module bodies | 509 rows | 509 rows | 18,930 ms | 32,353 ms |

The same old session saw the original value and the new session saw the
updated value in each case on both sides. The catalog case opened the
actual list form and observed its visible title. The baseline CLI at
`c737859d` refused the form on its owner classification and refused the
large stage at the old 128-row limit, leaving both stages intact.

The 16-owner case opened one managed form per supported owner class and
checked every visible title in each client. The old session continuously
reported all 16 original titles. The new session opened all 16 new titles.
The fixture has explicit form modules. Native partial import preserves an
existing module when the source file is omitted, which would otherwise
couple a simplified test layout to the original form code.

The eight-template case changed common text, spreadsheet, HTML, binary, add-in,
appearance and DCS resources and a nested catalog DCS template. The first client
kept its original session and continued reading seven original values. The new
client read the seven updated values. Both published the appearance change as
the same inflated XML with the changed color. All eight body aliases were
present and `ConfigSave` was empty on both sides. Seven inflated bodies matched
exactly. The spreadsheet had the same length and one different byte in its
header, and both clients observed the expected marker. The compressed streams
differed. The previous CLI refused the stage before writing and retained all
11 staged rows with their original hashes.

The seven-body stage changed one constant value-manager module, four register
record-set modules, one common command and a graphical template. The same old
client continued to read the five original callable module values and the
original grid step. The new client read five updated callable values and the
updated grid step. Both published all seven aliases and consumed `ConfigSave`.
The six `info` records matched exactly. Reassembling the V8 pages and normalizing
the BSL line endings gave six exact text matches, including the common command.
The graphical template matched after inflation. The four accompanying register
help bodies already matched after inflation and were admitted only as unchanged
companions.

The additional six modules were already present in both baselines. The CLI's
strict verification matched all 12,182 files before staging. Both HASP controls
kept the old session reading the two original register manager values. New
sessions read both updated values. Both publications emitted all six module
aliases and emptied `ConfigSave`. Each V8 `info` record matched exactly. All six
`text` elements matched each other and the input BSL after stripping the BOM
and normalizing line endings. The service, command and recalculation modules
were observed in the published aliases. The compressed streams differed.

The configuration-module control changed the managed application and external
connection modules under the configuration's module group, plus the sequence
record-set module. The old client called the managed application module in the
same session and continued to get `A`. The new client got `B`. Both sides
published all three body aliases with equal V8 `info` and source after BOM and
line-ending normalization. The ordinary-application and session modules had
experimental edits in the native source tree but were absent from the native
stage. The candidate input preserved their active source. Its strict staging
check matched 12,180 files and staged only the three changed bodies and three
service rows. An unedited filling reference used the active export's spelling
in the candidate tree, so the import did not regenerate its descriptor.

The large stage had 253 changed module bodies, 253 unchanged descriptors,
and three service rows. After apply both sides had empty `ConfigSave` and
253 corresponding body aliases. The `info` and `text` elements matched
byte-for-byte in every body. Full raw streams differ. The inflated V8
containers match after masking the element creation and modification times
and unused block padding. Dates differ in all 253 pairs. Seven pairs also
differ in padding.

Candidate binaries (SHA-256):

- `c737859d` for the three templates.
  `87ceb1d22a5ec6382d121ef33f2b46737492b78e6c7f7e01d30caefea6a1eec7`
- Code of `a895d3c4c` for the catalog form.
  `0b11fb408ca9e77c390f7eabf77c87ef5dec84374acbaa072ebef842ce5ee51d`
- Code of `2b7d1a723` for the 509-row stage.
  `d6e7d55a19a0c3d07a9d17048fe3f1e63da6d8e7814853ea53c3d34c62762ca3`
- All 16 typed owner classes.
  `c0dcfa33e7fd3cfb220a20d953d4a75ffcceab7ae91e0645b336328951168118`
- Seven common templates and one nested DCS template.
  `6d768d867a1fba2373392cc16c2f3414be09d0052b0a865886f2e3a613a3eada`
- Value-manager, record-set and command modules plus the graphical template.
  `f820807bbaf69d650fba0730c5ae7826fa450e3451efd1307d8dcb87cf7e83f8`
- Nested command, service, recalculation and register manager modules.
  `d67567f18f65f1a72e57b345ee430269eb3baa946ef9811e1aa7ee274b68da09`
- Two configuration modules and one sequence module.
  `40897b112dea07830fda4ce11e9fc9896ab477cf22895188a3f97d90f0e22523`

The row-limit unit tests exercise both 509 and 510 rows in all four planner
modes.

## Explicit LIVE checkpoint

A local integration of this change with PR #834 (`00cfa622`) was built as
`b3229196801c87f5bf07619ff02f201342da41364be6d4bf5314e707b9647f25`.
It ran `mssql-activate-staged-main --mode live --live-checkpoint
--live-compact-recovery` on 8.3.27.2342 and SQL Server 17.0.1155.3 against the
same 16-row module and graphical-template stage. While the target had a full
backup but no regular log backup, the dry run refused without publication.
After a checksummed regular log backup, the dry run and execution succeeded.
Both tail-log sets have checksums and meet at the same LSN. SQL Server ended
`ONLINE`, `MULTI_USER` and `FULL`. The 16 ordinary rows matched the staged byte
counts and SHA-256 digests, `ConfigSave` was empty, and there were no online
aliases or markers. The new hardware-licensed client read all six updated
values. This checkpoint ran with the target idle through publication.

## Additional command and configuration modules

Two isolated BSP 3.1.11.309 databases on SQL Server 17.0.1155.3 started
from the same backup with 9,829 rows in `Config` and an empty stage. The
input changed eight existing module bodies: commands of a data processor,
document journal, document, information register, report, and task, plus
the Configuration ordinary application and session modules. Native partial
import staged 18 rows. Native `config apply --dynamic=force` created the
generation in 18,608 ms, consumed the stage and published eight matching
body aliases.

The candidate used ordinary full-tree import and verified all 12,182 paths.
It staged eight bodies plus `root`, `version` and `versions`, retaining the
unselected configuration siblings. The previous binary refused those same
11 rows without changing any stage digest. The new public dynamic apply
completed in 10,622 ms and consumed the stage. For each of the eight
aliases, the complete `info` element and the BSL after line-ending and BOM
normalization matched both the native comparison and the requested source.
Compressed streams were distinct. This control measured SQL publication.

Candidate dev SHA-256
`54b2c2e4b36abc73e5d31efea545b6603f855e6427cde02a4cae9403128f07e8`.

## ERP УХ bot and integration modules

The native 8.3.27.2342 import selected three existing module files from
ERP УХ 3.3.5.1. It staged nine rows on SQL Server 17.0.1155.3. Each native
V8 body kept its `info` element and contained the modified BSL. The same
candidate restored the checksummed staged backup
`134282c45db101928f3cc75d2e8aad808390dad3dd8ed629d244fac55f08f85f`, verified
the three active and staged body digests, then executed public dynamic
apply in 124,548 ms. All three aliases exactly matched the native staged
compressed bytes and `ConfigSave` was empty. This control used native
staging and measured publication of the bot `.1` and integration `.0`
roles.

## Managed WORKER with a polling BSP client

The combined candidate with the scheduler census fix in PR #834 ran on
8.3.27.2342 and SQL Server 16.0.1220.3. The client kept PID 48392 and RAC
session `662b41d5-cd7d-453e-84e8-bff1aae33b1c` as worker PID 76948 was
replaced by 35232. Server calls advanced from 113 to 517. The CLI proved
the original client's normal exit and cold shutdown. All 16 ordinary
rows matched the stage digests, `ConfigSave` and online overlays were
empty, and the private ports had zero remaining listeners.

The polling control recorded 381 old samples, 42 mixed `AAAAAB` samples
between SQL commit and worker replacement, and 78 new samples. The last
marker reads the graphical template; the first five read module code. The
mixed samples fail the generation-consistency control for this cohort.
