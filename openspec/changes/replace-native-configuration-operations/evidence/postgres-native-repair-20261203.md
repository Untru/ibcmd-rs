# PostgreSQL first-publication repair — 2026-12-03

Independent disposable PostgreSQL lab. Platform oracles: 8.3.27.2214 and
8.5.1.1529. Sources: generated compact mixed-physical external-data-source
fixture (8 XML files, approximately 37 KB) and generated two-enumeration
fixture (an empty enumeration and an enumeration with three values). Every
database was independently restored/created and dropped after verification.
No application database, private configuration, or captured blob is committed.

## Native observations

Every repair mode (default, commit, rollback, fix-metadata) was measured on
both builds. The native process was interrupted at observed platform progress
messages, not simulated solely by setting a status flag.

| Native first-publication state | Before | Native repair postimage |
| --- | --- | --- |
| Stage or applied, including missing descriptor | Settled | Exact no-op |
| Malformed deletion list or dynamic history | Settled, malformed marker | Refusal, exact no-op |
| Mixed EDS, structure processing | 100, all staged physical Config clones, no NG | Exact no-op |
| Mixed EDS, acceptance of changes | 200, three empty NG relations | Remove only declared NG, status 100, empty created marker |
| Enumeration, data processing | 200, two empty NG relations | Remove only declared NG, status 100, empty created marker |
| Enumeration, acceptance of changes | 200, two NG relations, three deterministic rows | Remove only declared NG, status 100, empty created marker |

All successful interrupted repairs were followed by two successful native
force checks. Every retained service record header, part/payload, current
schema, existing relation identity and logical row was unchanged. A missing
descriptor remains missing; semantic checking is a separate operation.

Early data preparation has the original DBNames and no prospective
DBNames.New or .sinew records. Commit preparation may preallocate a prefix of
the full name book in current DBNames (mixed EDS: 52 to 55 entries), with the
complete prospective name book and persisted prospective SI. Both preserve
the exact Config clones and pending MobileVersions; the mixed EDS owner
registry/vector also survive repair. The populated enumeration under 8.5
changes its reference column storage from extended to plain; its empty
counterpart and both 8.3.27 cases remain extended. Raw catalog measurement
confirms the same storage transition for its covering index. This is not a
general allowance for arbitrary changed column policies.

Immutable native main matrix SHA-256:
`62f98c7acbaf26c4bbdb74823031a9e049f794ae5cb066fed7d167c482f24879`.
Native enumeration interruption matrix:
`3afd0c3dd00aee58e1f3621f02c98ffe399b40b8ce31919dd773628e3a69e5f2`.
Native enumeration physical storage remeasurement:
`5f568238ecd124d5385fc008071d0438d8ff17e6ae62e6ea485dba8b909a0501`.

## Own backend evidence

The isolated backend implementation is `01bdf2258`. A minimal standalone
probe linked the actual `ibcmd-config-apply` and `ibcmd-sql` libraries; it
had no platform lookup or execution path. Probe SHA-256:
`7bfa6f7486b8ee58347ca2de8c9f457a45c6943eb8b150c24ff2585af8d90740`.
Its replay of frozen native archives and controlled negative mutations was
**28/28 green** (14 cases per platform). All successful cases had a second
own repair with an exact unchanged snapshot; all refused cases had an
unchanged before/after snapshot. Six actual interrupted status-200 repairs
matched the corresponding native postimage across full relation and column
catalog, indexes, service row bytes/headers, schema records and nonservice
rows. Database name and restored-catalog OIDs were normalized only across
different disposable databases; within each repair all old relation OIDs
and filenodes were independently required unchanged. Two status-100
structure cuts remained unchanged. Negative controls included unclassified
NG relation, changed physical shape, prospective SI payload, and allocation
drift, each refused without publish or table removal.

Own replay immutable aggregate SHA-256:
`0c8646e47823195d916dfd2dbba8f7392a69874bfa02b372eec872bf20c49b4c`.
This proves the measured first-generation states, including deterministic
enumeration initial records. It is not a proof of arbitrary interrupted
existing-generation migration, partial nonempty NG seed lists, or unrelated
opaque repair markers. Such unclassified states must refuse before mutation.

## Locked visibility and continuation

`33dab728a` makes a PostgreSQL locked snapshot fail if a relation has
unclassified row-level protection. The transaction selects `row_security =
off` before reading; this setting does not grant privileges or bypass RLS,
and PostgreSQL refuses a query that would otherwise silently filter rows.
Both public and retained private lock sets require plain, unfiltered tables.

`6fd205f72` independently binds all 72 physical core relations to the
measured portable catalog definition before destructive first repair or
continuation. The shape query covers column types, defaults, constraints,
storage, index definitions and readiness, RLS, triggers, dependencies and
other persistent shape facts without using database-specific OIDs as
portable identifiers. The exact same 72 digests were observed in six
independent archive restores (ordinary staged, structure cut and commit
cut, both platform profiles, PostgreSQL 18.1-2.1C). Measurement index
SHA-256 `d30f7e5fac95841248202dfc24f2d8c47fa6d554dc10c13c7d2b466ec66e65f2`;
the committed digest map is the data-free reference. Other unmeasured
database catalog layouts remain fail-closed for this repair strategy.

The continuation planner projects only exact physical Config copies and
the classified pending parameter/Files records; the raw source remains
bound under the original transaction and inside the recovery artifact.
An ordinary non-pending source is not copied for planning. Both native
mixed EDS commit captures were replayed through own repair, rehearsal
(unchanged raw state), apply, applied validation and repeat no-op. Owning
the same database then recovering from the exact generated artifact
restored the complete raw status-100 source with surviving relation
identities unchanged. Both applied images matched native Config bytes,
logical DBNames and SI, owner registry, schema, typed column/index census
and newly created application rows. Existing host data was preserved
exactly; the unrelated native direct-apply `_DbCopiesInfoBaseUse` row and
native-generated opaque `.ui`/clock records differ across independent
platform operations and are not claimed byte-identical. The exact raw
post-repair recovery comparison does not normalize these values.

Standalone linked continuation probe SHA-256:
`0ff64a3d14f163ea49f398a51b18e8151f17e991c01dade7eea49a20cc6d7a03`;
both-profile successful smoke aggregate SHA-256:
`9b0201c1977471bafc7f77b7dbf4727753de777c9cd8d818971d0684111e2d6b`.
Three additional 8.3.27 negative controls (RLS on Config, RLS on a core
extensions relation, added column on that non-service core relation)
refused with unchanged physical snapshot and no recovery artifact. The
run stopped at its free-space guard before the remaining controls; the
one interrupted owned disposable database was explicitly verified absent
after cleanup. After free space recovered, the same sealed probe completed
**12/12** rejection controls (six per platform), including RLS on either
service/core relation, non-service core drift before both repair and
continuation, prepublication-copy timestamp drift, and prospective SI payload
drift. Each source and RLS state remained exact, and no recovery artifact was
created. Immutable aggregate SHA-256:
`cfd0186fe8b270d69e93145874d4b76d7f5652b7ed527ad0cb2d9d04b6360eb6`.
The first attempt at the complete eight-case continuation matrix was stopped
when free space fell below the guard; its sole owned database was checked
and dropped. After space recovered, the exact same sealed probe completed
the full matrix, using only the frozen native archives and one disposable
database per case. No new platform invocation or backend compilation was
needed.

| Actual interrupted first publication | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| Mixed physical EDS, structure cut (status 100) | PASS | PASS |
| Mixed physical EDS, commit cut (status 200) | PASS | PASS |
| Enumeration, data cut (status 200) | PASS | PASS |
| Enumeration, commit cut (status 200, three seeded rows) | PASS | PASS |

All **8/8** cases passed repair, unchanged rehearsal, first publication,
validation and repeat apply no-op, followed by exact raw recovery of the
post-repair preimage. The applied configuration and staged service payloads,
schema and SchemaStorage, typed column/index census, all new application
rows, logical DBNames/SI and EDS owner records matched the corresponding
ordinary native postimages. Existing physical relation identities and every
old data row were preserved. Independently generated host records, GUIDs,
clock records and DEFLATE encodings were not claimed byte-identical across
separate native and own apply operations. All eight own recovery comparisons
were exact including those raw values; all disposable databases were dropped.

Full continuation aggregate SHA-256:
`508a85045a57a6daf8ce6eaeed62664a32dc5543b958b31bf500325ba5cf6786`.
Per-platform receipt SHA-256 (27, 85 respectively):
`7caf65c9a79e614e02ee6bac5a36181750e379d6b99e192a3edce9157b2066fe`,
`9f263141cafbf7428dbacfe032fc0a36e981e4603a767e894b2482720d2d6bd0`.
This is the complete measured continuation matrix, not a proof of other
partial generated seed lists, interrupted existing-schema migration, or a
new integrated CLI/physical query route.
