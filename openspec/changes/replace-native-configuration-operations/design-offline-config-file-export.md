# Offline ordinary CF export (#831)

Historical `docs/import/evidence/sql2019-native-cf-twin-20261201.md` records
`config export --file` with a File context and a complete clean-room
configuration. The input is the configuration archive. Reuse the own CF
decoder and existing neutral storage-to-sources writer, with an explicit
complete writer receipt for this publication. The CLI adapter publishes the
verified private payload through the existing atomic output custody code.

The File context flags can occur in native scripts and do not select the
source; this route does not open those directories or connect to SQL.
Database selectors, named extension, partial/incremental and archive output
remain separate routes. CFE/EPF/ERF compatibility is separate because their
context and output contracts differ. Report custody uses a new separate path.
Retain the existing ordinary offline CF exporter and its compatibility flags.
