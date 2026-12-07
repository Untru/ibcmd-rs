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

## Ordinary XML to CF output

The same retained reference records `config import --out=<file.cf> <xml>`
using a File context. The ordinary package can be assembled independently
of the database by the existing base-free compiler. Bind the complete source
tree, compile from its private checked copy, render the compiled rows with
the strict ordinary CF writer and compare every source path and content.
The generation inventory is regenerated, as in the existing import route.
Publish only the verified rows through the no-clobber CF writer with file
custody, cancellation and a final recheck of the original input. Require
separate output, report and source paths. Reject research substitutions and
unsupported connection, extension or unchecked import options before work.
There is no implicit database operation; the optional File context is not
accessed. External packages and server-bound routes retain separate contracts.
