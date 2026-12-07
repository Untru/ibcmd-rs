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
| Managed forms of 16 BSP owner kinds | 16 changed form bodies | 20 rows | 17,604 ms | 8,935 ms |
| 253 existing common module bodies | 509 rows | 509 rows | 18,930 ms | 32,353 ms |

The same old session saw the original value and the new session saw the
updated value in each case on both sides. The catalog case opened the
actual list form and observed its visible title. The baseline CLI at
`c737859d` refused the form on its owner classification and refused the
large stage at the old 128-row limit, leaving both stages intact.

The 16-owner case opened one managed form per measured BSP owner kind and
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
- The 16 BSP owner kinds.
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

## Selected configuration module sources on 8.3.27.2342

The public `mssql-apply-source-change --mode=online` command applied
`Ext/ManagedApplicationModule.bsl` and then
`Ext/ExternalConnectionModule.bsl` on the same isolated MSSQL
16.0.1220.3 BSP 3.1.11.309 copy. It verified the local RAS process, its
bound agent and the exact physical SQL registration. A request using
the same registration with a different SQL database name failed
before staging.

The source custody check admitted independently held source files.
The SQL transaction locked an empty `ConfigSave`, captured all four
rows as written, and handed that image to the ONLINE publication
checks. The selected storage bodies used the configuration's contained
module-group UUID with suffixes `.6` and `.5`, respectively. SQL
readback matched each published alias to the SHA-256 of exactly one
compiled body and found an empty `ConfigSave` after both runs. The
second run used the first run's new generation as its old generation.
Both produced recovery artifacts. The runs took 839.502 and 843.967
seconds wall-clock. The first and second SQL stage writes took 505
and 487 ms.

Candidate `278989ae8854e607f49f5c32acc52e65cb08eb4d` built with
`cargo build --locked --profile iter --no-default-features`.
Binary SHA-256
`7cf4ff3aa30e85fc4e457cc52acc6ee5d5476e663db99eec9f14a3486c38afde`.
Report SHA-256 values were
`d829f193fd9382e734d422e07b131ee1c3e4091904b214f94a450f4d51ec991e` and
`3f18d2bb0acaa040898c8987d3dfaa5394826c3ac7a41337693012764e163c0f`.
The 1,018 root-library tests passed, with seven ignored. The source
control used an idle database through both publications.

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

## ERP УХ nested form owner proof

ERP УХ 3.3.5.1 has 6,939 body-owning parent descriptors. Their compressed
data totals 22,293,802 bytes and inflates to 142,266,189 bytes. Native
8.3.27.2342 selected a single existing managed form module and staged its
body, descriptor and three service rows in 105,908 ms. The previous binary
refused at the owner-graph row bound. Before and after the refusal, all five
stage rows had the same lengths and compressed digests.

The candidate with the expanded owner-graph bounds reached the child
descriptor and refused its revision. The active ERP form uses revision 14
with the default interface compatibility mode. The same native partial import
rewrites it as revision 13, with all other parsed record fields unchanged.
Native dynamic apply completed in 85,452 ms, consumed the five staged rows
and published both form aliases with their original compressed stage digests.
The stage backup was verified with checksums and then restored for the
candidate control.

The next candidate reached the body check. Its refusal identified the
existing root-59 body. Both native bodies have container revision 4,
five counted sections and two zero tail scalars. The original form has
the native 8.5 trailer and 67 root members. The staged 8.3 form has root
marker 50 with 54 members. The original body gains admission only as an
existing preimage, with the shared 8.5 trailer check and the same strict
section validation. Staged unknown layouts remain refused.

The public SQL-only CLI then applied the restored stage in 185,691 ms.
Its report selected the offline 8.3.27.2214 storage profile. The native
import and apply executables were 8.3.27.2342. Independent SQL readback
found 118,444 active rows, zero staged rows, and both aliases with the
same compressed SHA-256 digests as the native result. The measured CLI
binary SHA-256 was
`8e9432c4a2c801dc509f05d66b42d470b1f0131480c1d966da75e24ed7b4a622`.

## Managed forms owned by enumerations and filter criteria

The 8.3.27.2342 ERP corpus contains 2,076 enumeration and 16 filter
criterion descriptors. Together with the previously measured kinds,
the typed owner scan covers 9,031 descriptors, 26,332,208 stored bytes,
and 157,189,609 inflated bytes. The fixed 32 MiB stored and 160 MiB
inflated bounds cover this scan.

The native client module of one managed form per kind was edited. Native
8.3.27.2342 staged both edits in seven rows. The pre-change CLI rejected
both bodies because their owners were unproven, and the seven staged
rows were byte-identical after refusal. Native dynamic apply completed
in 90,213 ms. On the exact restored stage, the candidate public CLI
`infobase config apply --dynamic=force` completed in 217,465 ms. SQL
readback found 118,446 `Config` rows and zero `ConfigSave` rows on both
paths. All four compressed form and descriptor aliases matched the
native SHA-256 digests. The measured candidate revision was
`eab6ccc143ea35475e22637ca4c6fa04218cad39`, with binary SHA-256
`0e3e8755216fed71915b0fb41858423b1b89e7afe3d8426a13f3e5eaf1d8d78e`.

A smaller native 8.3.27.2342 corpus opened both owner kinds in the thin
client. The test form modules returned a generation-specific visible title.
The native and candidate clones began with the same seven physical staged
rows. The original native session read both A titles on 18 polls. Its fresh
HASP client read both B titles on three polls while the original stayed on A.

The candidate initially refused the stage before writing. The ordinary
`versions` map had 345 entries, and the staged and published native maps
had 348. The only new names were the three physically staged service rows
`root`, `version` and `versions`. The four changed metadata entries all
had staged rows. The native publication kept the staged version values.
The guard now admits that exact service trio on the first 8.3 generation.

On the unchanged refused clone, the fixed public dynamic apply exited 0.
The same HASP RAC session read both A titles on all 12 polls, including
seven after publication. The fresh client read both B titles on all three
polls. Both clients exited normally. ConfigSave was empty, the four
published form and descriptor payloads matched the native SHA-256 digests,
and zero private listening sockets remained.

The version-map comparison SHA-256 is
`9cab489fc166dd42ac197f9e4278aec4111c188562efc7a2e9b3a88393e0b1b1`.
The fixed release binary SHA-256 is
`e22e4927d255666cc16ad0bf46246785eb42a60590295f8c35cdd24e84b3441a`.
The HASP client receipt SHA-256 is
`2d2f80d759649c2a9fb4fe0f683000eb9bd78757fcd7fca71d9d082fc3397952`.

## Managed WORKER with a polling BSP client

### Generation-preserving publication

The public `mssql-activate-staged-main --mode=worker` command completed
on 1C 8.3.27.2342 and SQL Server 16.0.1220.3 with the local HASP keys
present and software licenses disabled. The candidate was built from
`682a883e6f3b4fbbd2e7fa5e1415cf64697cd2f0` with SHA-256
`621cb91f0ebd317b3c1cbab2c5d75beb20dee424df3af06973ed83079b261c38`.

The first thin client, PID 91556, retained RAC session
`80303974-096e-47f2-91df-a5b11b410279` across replacement of worker
39580 by 18684. The client identity and creation time matched, and
its server-call count advanced from 131 to 539. It read A on all
522 samples across publication and handoff. A fresh client (PID
74132) read B on all three samples while the original client recorded
another 14 A samples. Each sample checks five module values and one
graphical-template value. Both clients exited cleanly, with zero
mixed or failed samples.

The 16 published rows matched the staged byte digests. Both
`DynamicallyUpdated` markers were present, `ConfigSave` was empty,
and the 14 ordinary preimages for version and body reads remained
byte-identical. The CLI proved cold shutdown with zero remaining
private listeners. The aggregate JSON receipt SHA-256 is
`46858cf1341cf695d8ba40e6abcc8c888dbc13ff18eda9bf620d17ef6f0d8747`.

The repeat built from `a194d1f8c646e508998183857bca601355e5a9c2` had
binary SHA-256
`3b4a3634572892d2e1b12964cb156f1b73587ab564ea8a3003874018fc7169c7`.
The isolated 8.3.27.2342 warm-up showed hardware license records for
the thin client and the server worker in separate RAC inventories.
The same thin client and RAC session read A on all 531 samples. A
fresh thin client read B on all three samples while the original
client recorded 14 overlapping A samples. There were no mixed or
failed samples. The worker changed from PID 66200 to 90508 and the
old session's server calls grew from 117 to 533. The 16 published
rows and the 14 retained ordinary rows again matched their SHA-256
preimages. Both clients exited normally, the CLI exited with code 0,
and zero private ports were listening. The aggregate JSON receipt
SHA-256 is
`727bae1bb7196f482814a21294b4408872c71396f02c3470583ccba4e4441c52`.

### Historical in-place publication and native control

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

A separate native generation control published the same body cohort with
`config apply --dynamic=force`, then dispatched `rac process turn-off` on
the verified worker of an isolated cluster. The original thin client kept
its RAC session during worker replacement. Eight samples before the
replacement and four samples after it all returned the old generation.
This establishes generation pinning across a native worker replacement.

In a separate isolated test, the original client completed all ten polls
while `sessions-deny` was active. A `Config` table lock on the SQL Server
2022 test database with read-committed snapshot enabled also allowed the
original client's reads. After dispatch of native retirement, the
original worker remained visible for the 15-second lock interval. The tests
released the settings and locks and stopped their private clusters.

A separate bounded trial held a schema modification lock on the private
`Config` table by reapplying its existing lock-escalation setting inside
a transaction. SQL observed a blocked schema reader. Native
`rac process turn-off` returned zero, but the original worker was still
alive at the 50,098 ms limit. After rollback, the final census left the
original RAC identity unverified. The client produced zero successful
samples during the 60-second follow-up.

The shared staged-metadata check admitted the 16-row BSP stage through
the built-in SQL client on the same SQL Server 2022 twin and produced
transaction preconditions that ran successfully inside a rolled-back
SQL transaction. On the isolated copy the check refused a changed
`ConfigSave.root` as a structural edit, and the previously generated
transaction preconditions rejected the row as drifted. After restoring
the test row, the same stage was admitted again. The control exercised
the admission and transaction assertions without publishing a generation.

## Guarded ONLINE preflight and native multipart headers

The public 8.3.27.2342 `--retain-for-undo` control used a separate restored
BSP database on SQL Server 16.0.1220.3. The first run stopped before
publication with the existing SQL 16.0.1000.6 admission. The second reached
the broader capture on 16.0.1220.3. Its original capture guard also stopped
before publication. Independent SQL snapshots matched all five storage
tables after the second refusal. No generation marker or undo witness was
created, and the isolated cluster had zero listening sockets after teardown.

SQL showed 9,827 Config parts for 9,824 names. Two objects used multipart
storage. The first had three physical parts of 10,000,000, 10,000,000 and
2,349,292 bytes. Its three headers all declared 22,349,292 bytes. The second
had two parts of 10,000,000 and 974,171 bytes, both declaring 10,974,171.
All five tables passed an independent complete-part check. The capture now
verifies contiguous part numbers, the repeated total and the sum of the
physical byte lengths, while its SQL assertions compare both header and
payload for every part.

A separate public CLI invocation used a lab login without complete SQL
session visibility. It returned error 57573 before creating a managed owner
or opening any of its selected ports. The receipt SHA-256 is
`65034e7d61658472d1d3f93018b942819f3c99a0e2d0d956684004568c479487`.
The multipart inventory SHA-256 is
`c3adfbe92fa7dfcdcc71f3e9384cc7b8026167526525433ed4577f6e08042ef4`.

The multipart-aware release `a33a533b7` then published and verified the
ONLINE generation. The CLI asked again after an invalid choice and accepted
the corrected `undo`. The rollback outcome remained unproved. An
independent read matched the published image in all five tables, with
9,842 Config rows, an empty stage, one generation marker and zero undo
witnesses.

The SQL login's default catalog was the target database. A separate control
with that login reproduced error 57564 when a second connection remained in
the target catalog. The same guard passed when the other connection started
in `master`. The login could read backup history and add an extended
property inside a transaction that was rolled back. The next candidate
opens its guarded ONLINE pool explicitly in `master`. The target database
checks and no-foreign-session guard still run in the actual undo transaction.

On release `ec0f66933`, the public ONLINE command published the same
16-row stage on a fresh isolated database and confirmed generation
`d9623b97-c8d2-4fb6-9d42-2c1e29d60486`. Four connections were idle in
`master` after publication, despite the login defaulting to the target
database. The CLI retried the invalid choice prompt, then completed the
requested undo with exit 0 and `guarded_online_undo=undone`.

Independent SQL readback matched the complete original Config, Params,
ConfigCAS and ConfigCASSave maps, including physical row headers and
SHA-256 digests. Both multipart objects retained their original parts.
The consumed stage was empty, exactly one rollback witness existed, and
the managed lifetime ended with zero private listening sockets.

The CLI binary SHA-256 is
`6fc127ea723fa1191bc6fe47c68f5f83dab32063bf9c1921762b460c5c5033bb`.
The receipt SHA-256 is
`10b445b88b5fc05f1760d0a1785566cdeec64baec7c90f7bc3370b7d47d22ed0`.
The pool inventory SHA-256 is
`c27a8e8fe732d5cf11c12928463695a5e83dcf975d299fffa42da110d8b167bb`.

## Protected source companion refusal

The public 8.3.27.2342 `mssql-apply-source-change` command selected
`Ext/ManagedApplicationModule.bsl` on the isolated database used for the
two earlier ONLINE source publications. An independent process held a
writable handle to the companion `Configuration.xml`. The command exited 1
with Windows sharing error 32. The file hash and complete Config and
ConfigSave manifests matched their initial values. No recovery artifact
was created. The private RAS and agent listeners closed after the control.
This exercised the compiled-source custody refusal with a real writable
handle on Windows.

The binary was the same `ec0f66933` release used for successful ONLINE
rollback. The refusal receipt SHA-256 is
`b1aa070f32483982e3e96de84f45ae020fe51ec183f68652b6fb15e1ea5811d1`.

## Managed WORKER with 509 staged rows

The public `mssql-activate-staged-main --mode=worker` command ran release
`ec0f66933` on 8.3.27.2342 and SQL Server 16.0.1220.3. The dedicated BSP
clone used the embedded polling form and the HASP-only host configuration.
The first attempt was refused before publication because the test launcher
normalized the path in the observer ready file. The raw path differed from
the launched argument. The full 509-row stage and the absence of a generation
marker were verified after the refusal. The retry passed the path the CLI
emitted as its client argument.

The retained client read generation A on all 506 polls. Its process birth
and RAC session UUID were unchanged after the worker changed from PID 66984
to 76540. Calls on that session increased from 102 to 500. The fresh client
read B on all three polls while the original client recorded 16 overlapping
A polls. No failed or mixed polls were observed.

All 509 published physical row names, byte lengths and digests matched the
stage once the alias names were mapped to the new generation.
The 507 retained ordinary payloads matched their original digests.
ConfigSave was empty and Config and Params each held one generation marker.
Both clients exited normally, the managed command exited 0 after confirming
cold shutdown, and an independent port read found zero private listeners.

The receipt SHA-256 is
`e6b7ec97d8debc6f4fb17074dd6424feddb14594fa41dbc28df146b22fadf8c1`.
The 509-row published inventory SHA-256 is
`a15fbc78afba126d9a642cc7d5a602185eb2ccdfe5ed3045683722b0cdc2bee4`.

## Extension source boundary on 8.3.27.2342

The same release returned exit 1 for the ONLINE source change to
`CovCombined.Cov_ActivationForm` because the exact 8.3.27.2342 profile
lacks `mssql.extension.write`. A sentinel RAC executable path confirmed
that the capability check runs before RAC is invoked. Independent SQL
readback on the preserved extension-control database matched the physical
keys, declared sizes and payload hashes in Config, ConfigSave, ConfigCAS,
ConfigCASSave and Params.

The [native form oracle](../../direct-mssql-online-activation/evidence/extension/form-publication-83272342.md)
records a successful publication of this form. The refusal receipt SHA-256 is
`ca6e34d0b16e88bef01c520b9b8be5ec52adbbc301c156c785f350656e616059`.

The public `mssql-dump-extension --platform=8.3.27.2342 --image=active`
command read the published CAS root from the same control and exported
all 46 files byte for byte with the native tree. The compare receipt
SHA-256 is `d776422d09f79c236ee2dd16ea549388c20035ed306eeb821a7dcf80a2e83549`.

The native CAS root declared extension storage format 80,327. The candidate
profile admitted that format on exact 8.3.27.2342 for the next comparisons.
The native and candidate targets were restored from one checksummed backup.
Their initial five-table SQL inventories matched. The candidate dry run
left every part unchanged. Both publications and native exports exited 0.
The candidate consumed a 44-row stage and changed only the selected form
in the staging report. The output trees matched all 46 paths and 45 file
hashes. The 46th file, ConfigDumpInfo.xml, matched byte for byte after
removing its 43 `configVersion` attributes from each copy.

The extended control compiled a polling managed application module into a
third disposable clone and read the actual title of the form's visible
group. The original HASP thin client on RAC session
`5fd7f8f4-422d-4f4e-ac34-5b322a53f766` read title A on all 48 samples, with
35 samples after publication. The first fresh HASP client read B on all three
samples while the original client was still reading A. Both clients exited
normally, and the scoped cluster teardown left zero private listening sockets.

The release binary SHA-256 is
`5fbbcfa5377b6a30864bcd2148f02a7fa46a280eee72eec5aa1176d63c766470`.
The twin comparison receipt SHA-256 is
`a91c3d30b92e16b566ba1e67bcca09c8a84ee616fcef17fbd9cea02e6fa89254`.
The HASP client receipt SHA-256 is
`d83e00ebc7f5c8de53dfc75a7157eec54317a28c8dcb5912747829599ed285c2`.

A second client run retained title B across two consecutive ONLINE
publications. The same HASP RAC session read B on all 92 polls, with 44
after the second publication. A second HASP client read C on all 47 polls
and stayed connected across the second publication. A third HASP client
read D on all three polls while the other two clients continued reading
their own generations. The second publication recorded the first CAS root
as its preimage. All three clients exited normally. The repeated receipt
SHA-256 is
`0446909c88ba17bc21e8ad45aa8429b8bdfd996dbc932b32dad81f701cb0ff0f`.

The final profile requires a local native RAS registration physically bound
to the SQL target. It admits ONLINE publication and checks format 80327 on
both the active and staged CAS manifests. In the follow-up run, the same
endpoint and infobase UUID with a different SQL database refused at
registration verification. EXCLUSIVE refused at mode admission. Complete
physical inventories of both databases were unchanged after the refusals.

The correct registration passed physical verification in the source,
staging and publication reports. The command published 44 staged rows.
The same HASP RAC session read D on all 66 polls, including 34 after
publication. The fresh HASP client read E on all three polls. The clients
exited normally and an independent port read found zero private listeners.
The release binary and receipt SHA-256 values are
`9e9267cac8ba2fc60ccc8d8e8b997244449e73bbc75de93b24be4af3360c2daf`
and `51134fe3e4b7afd767186b5b63e734557b20ed1a84bb7f75c19827dcf5f3ea43`.

## Offline CF boundary on 8.3.27.2342

The native 8.3.27.2342 and public candidate CF load commands loaded the same
search-form CF into copies of one native empty file infobase. Each command
exited 0. The staged XML trees matched across all seven paths and file
hashes, including ConfigDumpInfo.xml. Native apply exited 0 on both
copies. Native export of the applied configurations again matched all seven
files byte for byte. The CF SHA-256 is
`6d291a7f3ec5fa4665ae689a016b9e50cf54a05a7411eb8855ee1401cc6024d0`.
The receipt SHA-256 is
`b3cee179539cf9d11002c04674a375e9ff7e10e0237c99c37684be3df15e92bc`.

A second pair used fresh SQL Server 16.0.1220.3 databases and the same CF.
All ten create, load, apply and export commands exited 0. Both native
exports of the stage and both native exports after apply matched in all
seven paths and file hashes. The candidate had an extra empty `deleted`
row before apply. After apply the only SQL part difference was `versions`.
Inflating both versions rows showed that only the GUID of the `versions`
entry itself differed. All other physical part names, numbers, lengths
and payload hashes matched. The comparison receipt SHA-256 is
`2ad9fb3a0977b91d8761719d0494ca72e2612aae1f0c9847680577691bed3715`.

## Idle compact LIVE with 509 staged rows

A checksummed copy of the native 509-row stage was restored to a private
SQL Server 17.0.1155.3 database on the 8.3.27.2342 host. Independent
inventories of the original and restored ConfigSave matched. The public
compact LIVE command completed both cycles. A separate public continuation
returned `already_complete` and did not execute either cycle again.

All 509 active part keys, lengths and SHA-256 digests matched the staged
payloads. ConfigSave ended empty. Config had no dynamic markers or aliases.
Native backup headers reported two checksummed, force-offline log sets on
the same recovery fork. The first set ended at LSN `69000010202400001`,
where the second began. The test used an idle registration.

The receipt SHA-256 is
`8227f8cfcb8f3b8439c4ba14158cd2c864fa749c13552fba827758ff63d5373b`.

## Held-source comparison and extension staging names

The patch and delta comparisons can check the scanned files against the
held source census. Matching digests use only the census. Semantic XML
comparison reads the original bytes from the same held tree. Regression
fixtures check unequal digests, missing and extra files, and an explicitly
selected module below a directory skipped by a recursive walk. This covers
the comparator. The full public source intake and retained SQL session
criteria remain open.

An isolated SQL Server 17.0.1155.3 control ran the rendered extension stage
row guard against a temporary table with a case-insensitive `FileName`
column. The captured spelling passed. Changing only the case or appending
a space preserved ordinary SQL equality and returned error 57203 from
the guarded comparison. The control measured the row predicate in
isolation. The 8.3.27.2342 client observation above covers publication
with an unchanged stage.

## Retained SQL session for configuration module publication

The exact ONLINE configuration-module route uses one built-in SQL session
for source preimages, staging and activation. Staging returns its server
session ID alongside the four physical rows. The publisher transfers the
proposed and expected rows as parameters to session-local storage. The
publication transaction compares the staged inventory by physical spelling
and hashes. Before COMMIT, it checks the original SPID, the bound database
and the empty stage. The transport requires an explicit COMMIT receipt on
that session. The guard script is retained for inspection and refuses
execution with error 57254.

Two live SQL Server 16.0.1220.3 tests verified parameter transfer, precommit
observation and receipt on the original SPID, confirmed rollback for a
rejected postimage, and refusal to reconnect or replay after a simulated
failure response following COMMIT. An independent connection read the
single committed row in the latter control.
