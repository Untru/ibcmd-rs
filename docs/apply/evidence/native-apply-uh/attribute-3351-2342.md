# ERP УХ 3.3.5.1 — add one catalog attribute

Measured with native 8.3.27.2342 on Windows x64, SQL Server 17.0.1165.4,
Cyrillic_General_CI_AS. This independent corpus differs from the earlier
3.3.3.3 module run. No vendor XML, database identifiers, customer records,
raw SQL, event payloads or credentials are distributed.

## Inputs and preparation

- Vendor distribution CF, 1,648,395,391 bytes, SHA256
  `ff27cf72694b66c776211b9f23d1829096432268ed6be87d4eddd32b7468dd59`.
  Verified the local copy against the read-only original and checked the
  configuration version in native XML.
- The initial native create with load and apply hit the 60-minute limit.
  Once its process and session were gone, 118,440 staged parts (1,601,144,507
  bytes) matched the corresponding .new parts by name, part, size and SHA256
  with no gaps or duplicate parts. A separate native exclusive forced apply
  finished successfully in 1,167 seconds. No .new or staged rows remained.
  This preparation is excluded from the measurement.
- Native reference export and metadata check returned zero. Created a copy-only
  compressed backup with checksums, verified it with RESTORE VERIFYONLY and
  restored a separate disposable clone. Backup SHA256
  `87f75f7fa6d270e69e6769301ff07e55d3f40fe7dd039155015314beba558e56`.
  The baseline strict snapshot verified 118,475 physical parts, including
  1,636,060,256 bytes of stored payloads.
- Added one optional variable String(25) attribute with a fresh UUID to one
  nonhierarchical catalog. Removing the insertion reconstructs the original
  XML byte for byte. Preserved the catalog UUID. No other session or stage
  was present. A single native partial file import took 75 seconds.
  ConfigSave held the edited descriptor plus root, version and versions.
  Only the staged descriptor contained the new name and UUID.

## Scope and completeness

Ran native `infobase config apply --force --dynamic=disable` with
`scripts/apply-trace/capture.ps1`, strict physical snapshots, statement events,
raw XML, TSV and XEL retained privately. The server-side predicate restricted
all events to the clone database ID from the start. Only work in that database
context is covered. No other database traffic or server-wide trace is required.
The local inspection connection used Windows authentication and trusted the
self-signed localhost certificate explicitly. No global setting changed.

The command returned zero in 114.6 seconds. One XEL file, zero dropped events
and buffers, stop confirmed, temporary session removed. Independent parsing
of RS-delimited XML and compressed TSV found 28,032 matching event identities,
sequence 1 through 28,032 exactly once, one database and one client PID.
The report counted 27,512 statements, 236 groups and 31 committed transactions.
`check_capture.py --require-physical` passed. Separate `verify_physical.py`
runs verified 118,479 parts (1,640,086,915 bytes) before and 118,475 parts
(1,636,057,042 bytes) after apply.

## Writes and final state

The report classified 144 service writes (64 DELETE, 53 UPDATE, 25 INSERT,
two TRUNCATE). These count operations including transient writes and zero-row
effects. The table below separates them from durable snapshot differences.

| Service | Operations | Snapshot effect |
| --- | ---: | --- |
| Params | 98 | 21 physical updates, seven logical content changes, 14 metadata-only |
| Config | 24 | Four physical updates, two logical content changes, two metadata-only |
| Files | 9 | MobileVersions.dat and extd_props_cached/gc.mrk changed |
| SchemaStorage | 4 | One updated row |
| ConfigSave | 2 | Four deleted parts, no remaining rows |
| DBSchema | 1 | One replacement |
| _DbCopiesInfoBaseUse | 1 | One replacement |
| _DbCopiesInitialLast, _DbCopiesUpdates, _DbCopiesTrChObj, _DbCopiesTrChanges, _ExtensionsRestructNGS | One each | No net change |

Params updates covered 16 .si rows, two .ui rows, DBNames, DBNamesVersion-DBNames
and siVersions. Only seven service tables changed checksums. No application
data table changed row count or checksum. Of 21,276 tables, one changed
structure, none were created or dropped. DBNames mapped the original owner
to the same Reference and the new UUID to one Fld. SQL metadata confirmed
an nvarchar(25) NOT NULL column with a 50-byte maximum. The published
descriptor matched the staged descriptor after decompression.

Native export and metadata check returned zero. SHA256 comparison over both
140,989-file trees found no added or removed paths. Only the catalog XML
and ConfigDumpInfo.xml differed. The exported catalog matched the edit byte
for byte. The dump inventory grew from 250,121 to 250,122 entries, with one
new entry, no removal and one changed version among existing entries.
