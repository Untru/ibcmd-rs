# Existing ScheduledJob publication — next native oracle (#817)

The first-publication ScheduledJob implementation creates the native table
and initially predefined instances. It does **not** establish how native
apply updates a previously existing runtime job, particularly one whose
description, key or activation condition a user has already changed.
The descriptor/body must not simply be promoted while neglecting its
application table, and an initial seed must not overwrite existing jobs.

## Read-only comparison of retained independent first applies

Compared the successful standalone `predefined` source cases on each exact
profile from the independently measured native manifests:

| Manifest | SHA-256 |
| --- | --- |
| `initial-scheduledjob-standalone-42a1a72c23` | `2915eda5dc741ed99f8e7aecfa6c481b5c6cd6fa8450166008d43642c0692cdb` |
| `initial-scheduledjob-standalone-multiline-497b28e463` | `314c061fd642efffd98e7a3020a7526a610d9a4cb47a7d3f222ab211bc5659d0` |
| `initial-scheduledjob-standalone-textshape-5c2a6bdb52` | `81457c4afe5a2000a91bdb417e72acd9f8748c1a2a6cbe056e8fb07cccf692e6` |

In each comparison the complete source path inventory matches; only the
single generated `ScheduledJobs/CovPredefined_true.xml` differs. The physical
table definitions, DBSchema, SchemaStorage and all sixteen `.si` payloads
plus DBNames match exactly. The raw `CONFIG`, `FILES`, `PARAMS` and the
predefined instance relation `_ScheduledJobs53` differ; the other table data
match. FILES differences are the native CAS GC marker, MobileVersions and
extended-property cache marker, not additional application data.
These job-only controls do not contain a populated unrelated application
table; their invariance is not a populated-data migration proof.

| Runtime | Changed descriptor variant | Table definitions | SI + DBNames | Differing instance fields |
| --- | --- | ---: | ---: | --- |
| 8.3.27.2214 | multiline | 71/71 | 17/17 | `_ID`, `_DESCRIPTION`, `_JOBKEY`, `_ACTIVATIONCONDITION` |
| 8.3.27.2214 | textshape | 71/71 | 17/17 | `_ID`, `_DESCRIPTION`, `_ACTIVATIONCONDITION` |
| 8.5.1.1529 | multiline | 71/71 | 17/17 | `_ID`, `_DESCRIPTION`, `_JOBKEY`, `_ACTIVATIONCONDITION` |
| 8.5.1.1529 | textshape | 71/71 | 17/17 | `_ID`, `_DESCRIPTION`, `_ACTIVATIONCONDITION` |

These are independent fresh generations, so the fresh `_ID` and raw
activation-container timestamps/padding are not evidence of an existing
instance's identity or activation mutation. The initial job evidence already
establishes the normalized native activation stream and stored-to-instance
line-ending conversion. This comparison establishes that the runtime
relation is a necessary publication subject, not that a native existing
apply overwrites the displayed values.

## Required compact existing-state measurement

Reuse the exact small standalone donor, with the same Configuration and job
identity on each platform. Obtain a native stage and apply on an isolated
copy, with no running scheduled jobs. Start with ordinary empty and disabled
predefined one-instance controls, then repeat with independently changed
runtime description/key/activation values and user-created instances. Vary
only measured descriptor properties first (description, key, Use and retry
defaults), then actual schedule-body changes, membership/removal and rename.

Record before, staged, after and repeat complete config rows, DBNames, SI and
cache versions, schema and physical definitions, every job-table cell and
unrelated application records. Compare job identities and runtime cells
exactly within the *same* database timeline; normalize only the previously
measured native physical time/padding of a newly generated activation frame.
Measure whether a changed default updates an existing predefined instance,
preserves a user-edited value, or changes only later-created instances.
Do not assume any of these outcomes from first publication. Include a
refused malformed stage and verify source and backup remain unchanged.

Native commands and disposable copies remain on F with the existing 15 GiB
File reserve plus the anticipated native work cache; live SQL needs 20 GiB.
No native process or new laboratory directory was created for this read-only
comparison. The separate existing-state oracle is outstanding; only then
extend the shared typed job descriptor and application-record plan across
File/PostgreSQL/MSSQL. Existing job and data preservation remain mandatory.

## Prepared first-phase driver

`tools/native-existing-scheduledjob-oracle.py` pins the above three manifests,
both native executable hashes, and the historical read-only physical File
reader. It checks each complete donor source tree, applied database and raw
snapshot before deriving a single job-descriptor edit. The five independent
cases per profile are multiline description/key, textshape description,
retry count/period, predefined off, and ordinary to disabled predefined.
Unlike separate first applies, each case stages and applies against its own
copy of the exact previously applied database. The command preserves the
full before/staged/applied/repeat images and rows locally, reports job row
identity and per-cell hashes, table/definition hashes, service row hashes,
command receipts and complete output-tree hashes. It rechecks the original
controls and edited input after the execution; an unreadable relation is
not represented as zero rows.

```powershell
python -B tools/native-existing-scheduledjob-oracle.py `
  --lab-root $lab --native27 $native27 --native85 $native85
# Add --execute only when the read-only preflight is eligible.
# Optional repeatable --profile and --case select independent measurements.
```

The read-only preflight succeeded for all ten source edits and verified the
exact binary identities. The snapshot census on the two original controls
read 71 table definitions and one job relation per profile. Same-snapshot
comparison found no differences; the independent multiline controls compare
as different job instances, which is why they are not a same-stage oracle.
No native execution was attempted. The previously measured 805.7 MB runtime
caches drive a conservative **1.5 GiB allowance for each new profile cache**
and 64 MiB per selected case, all in addition to the existing 15 GiB reserve.
The 10-case budget was 3,892,314,112 bytes and the preflight had free space
16,178,667,520 bytes: it correctly reported `eligible: false`. All new caches
and observations will be retained on F; none is shared with a previous run.
This is a driver for the uncustomized first phase only. Runtime-overridden
instances, schedule body changes, additions/removals/rename, unrelated
populated relations, malformed stage refusal and SQL are still separate
required evidence.

## Native first-phase existing-state observations (2026-12-04)

After space was restored, the exact previously prepared driver ran all ten
controls on disposable File copies with separate native caches. The completed
manifest is `native-existing-scheduledjob-2c906c4f78b8475f9cb1257766687f7a`,
SHA-256 `27cb23fc61f506340d81b507c3046d271edb9f008228a28fdb9aed244c8c190e`.
All ten native import/apply/export/repeat sequences completed; each staged
import changed only CONFIGSAVE. The native repeat had no table differences
in all ten cases. The complete raw row deltas show the same behavior on both
8.3.27.2214 and 8.5.1.1529:

| Edited descriptor | Added instance | Removed instance | Retained-instance changed cells |
| --- | ---: | ---: | --- |
| Multiline description/key | 0 | 0 | `_ACTIVATIONCONDITION` only |
| Description textshape | 0 | 0 | `_ACTIVATIONCONDITION` only |
| Retry defaults | 0 | 0 | `_ACTIVATIONCONDITION` only |
| Predefined true → false | 0 | 1 | None |
| Ordinary → disabled predefined | 1 | 0 | None |

In particular the runtime description, key, retry settings, identity and
other instance cells are **not** overwritten by the retained descriptor
changes in these measured uncustomized cases. No other non-configuration
table changed. All 24 present activation blobs (before, applied and repeat)
were then read with the existing Format15 `cf inspect --compression stored
--element '$Stream$'` command: exactly one stream, 40-byte element header,
146-byte verified payload, identical payload SHA-256
`4e603da63b7bd1e8c82abf986f4e9cd673e9d1aa6a9de4083a249591d40beca5`.
Comparison receipt SHA-256
`638836a411a486a8fc6c31c17a7638f73d1a507bba1ba6b2acc8f9136e163572`
and reader binary SHA-256
`af411188f435f7dc4badb91675de6d1645648f6fcda312247ef55b13c267d521`.
Thus the logical default schedule did not change. The reader did not assert
byte equality of the non-time portion of every element header; the native
raw blob differences are retained in the report. The native result is not an
implementation: the typed existing job plan, actual candidate File/SQL
publication, customized/user-created instances and membership changes remain
open, including failure atomicity and populated unrelated data witnesses.

## Frozen runtime evidence and candidate refusal (2026-12-04)

The sealed ibcmd-rs `14ec97e87394a20fd545fdf5003f2234add7f53e`
candidate (SHA-256 `af411188f435f7dc4badb91675de6d1645648f6fcda312247ef55b13c267d521`)
refused all ten exact saved CONFIGSAVE stages before publication, with the
complete File image unchanged in every case. Its refusal classified the
retained `ScheduledJobStored` description/key/retry and predefined edits as
unsupported. Manifest `scheduledjob-candidate-red-a181dc68de794178a6f2b5059f19f712`,
SHA-256 `dd5698fef27f6ab520ba9ffceeb2515ea5f772e068a3953cc8e9e622796ef513`.

A separate historical, partial 8.3.27.2214 control seeded a disposable
database with two disabled generated runtime rows: an existing predefined
instance with customized values and an ordinary instance with a different
identity. The seed used the File mutation writer, source SHA-256
`a7df5a0e64c29d6068f5f3391bca4fc13bd923835abee2cc100ab6533e8bfb91`,
executable SHA-256
`3b3998438f8dba3e76e732d489c58514526cf280bd197395c59d5e26a822f4d1`.
The descriptor description/key and retry changes preserved both instance
identities and customized runtime values. Turning Predefined off then
removed only the predefined instance. The four physical readback SHA-256
values (seeded, description/key, retry, predefined-off) are:

- `d14ea4ad987b101309bfea58cb7fb2c14fae4973d9ef03398338b6779febf579`
- `b9eeef637b326e4f4cdc9f17bc0253451bc1e47fb38874290d10ce36e19bf86d`
- `386bbd0e517ca0748741a0a6b6ecac41dd1b92d12cf5c318dd23be72d43dafeF`
- `7c351578d4ff957939a35ba7e7f5cc06108c4b798128de2ade356a0cb837da2a`

The final repeat/inverse and the customized 8.5.1 control were not executed.
These observations are frozen evidence; no new native source I/O is allowed.
All new imports/exports and actual lifecycle replays use verified ibcmd-rs.
