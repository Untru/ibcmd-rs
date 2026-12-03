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
