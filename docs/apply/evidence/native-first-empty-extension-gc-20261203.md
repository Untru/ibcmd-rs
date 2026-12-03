# Empty extension-store first publication bookkeeping (#817)

Independent frozen native census: 23 first-publication cases and two
ordinary retained Help cases, exact 8.3.27.2214 and 8.5.1.1529, including
full Coverage across File/PostgreSQL/MSSQL. Census SHA-256:
`dd2324cead85904ad32d3173eb2f29ae5f7b9e8b658c0da22a2ca5184ec346b1`.

All 23 initial staged/created bases had zero rows in ConfigCAS,
ConfigCASSave, both ExtensionsInfo and both ExtensionsRestruct relations.
The two markers were absent before apply. Native 18 positive cases write
both markers (physical new relations or predefined WebSocketClient existing
core seeds); five descriptor-only cases do not. A Consts number reservation
alone does not trigger the sweep. All repeat readbacks retain the markers;
ordinary existing Help changes retain their original values.

Both native Files rows are one part, attributes 0. `CAS_GC_Info` is a literal
uncompressed UTF-8 BOM + `{0,YYYYMMDDhhmmss}` (21 bytes). The cached
properties GC marker is 9 bytes: tag `0x11` followed by a little-endian u64
calendar clock, 10,000 ticks/sec from 0001-01-01. The two clocks, Creation
and Modified agree to seconds in native readbacks. SQL Server physical
header years are offset by the verified `_YearOffset` (2000 in the measured
bases); the payload always uses the logical calendar. File and PostgreSQL
headers are already logical. A generated File test first observes the
missing marker on the physical path, then checks all four positive/negative
scenario families on both profiles and repeat file identity.

The plan only generates the bookkeeping after the real backend validates
its empty extension-store preimage. File uses the same held writer and
initial environment gate; PostgreSQL holds all public relation locks and
now checks both additional restructure relations; SQL Server's existing
first-publication/recovery guards recheck all six preimages and the year
offset under locks. The two Files rows are included with the other service
rows in publication and recovery. Existing or nonempty CAS garbage
collection and opaque platform-specific identity/licensing state remain
separate; no deletion of unknown data or oracle identity copying occurs.

Independent review extended custody to an explicit existence check for every
SQL Server extension-store table: missing is not proof of empty. SQL Server
also reads both logical and shifted header calendars from one bound clock
sample; subtracting a year offset from an already shifted calendar would
lose leap-day information if SQL's `DATEADD` clamped February 29.
