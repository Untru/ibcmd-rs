# Active readers and a subsequent export on 8.3.27.2342

Local SQL Server 17.0.1165.4, Cyrillic_General_CI_AS, Windows authentication,
self-signed certificate trusted for the localhost subprocess only. The cluster,
thin clients and native ibcmd used 8.3.27.2342. Rust used the 8.3.27 family
option for dynamic apply (2214 policy). This does not admit the exact 2342
policy. The exact build refused dynamic apply on the initial module control.

## Publication

Create a fresh SQL database per run with Rust from the same synthetic CF
for each pair. A separate native create attempt on the template CF failed
with a stream format error. The comparisons below concern apply.
Use Rust partial import of the unchanged XML descriptor and changed body,
then apply with `--dynamic=force --force --session-terminate=disable`.
The template returns A or B via a server call reading a common text template.
The catalog ListForm calls a server function in its own form module returning
the session number and value. For the form start from the exported tree,
since the initial bootstrap XML differed from the exported form. Two thin
clients poll before publication, a third starts afterwards. RAC showed HASP
for the clients and rphost. No client changed session number or value.
Rust publication below is unmodified c811e9af8.

| Body | Apply | ms | Three clients overlap ms | Samples A/A/B | Max gap ms |
| --- | --- | ---: | ---: | --- | ---: |
| Common text template | Native | 4410 | 17457 | 143/131/24 | 1176 |
| Common text template | Rust | 662 | 7373 | 36/28/14 | 1192 |
| Catalog ListForm | Native | 4442 | 29452 | 77/67/35 | 1260 |
| Catalog ListForm | Rust | 864 | 7669 | 39/32/14 | 1204 |

Five ConfigSave rows became zero. Config gained three generation aliases
and DynamicallyUpdated. Native additionally created two .ui caches in Params
and changed locale.inf and ibparams.inf. Both template exports read B.
No visible layout edit, mixed object stage or long-running soak was tested.

## Export after publication

After either ListForm apply, a default export failed with a repeated part 0.
The table had one part per physical name. In Rust byte order the marker
precedes the lowercase UUID starting with c. SQL Server orders it after that
UUID under the test collation. Parallel slices overlapped. Reproduce the
multipart boundary on SQL Server using this temporary table in one session.

```sql
SET NOCOUNT ON;
CREATE TABLE #parts(FileName nvarchar(255) COLLATE Cyrillic_General_CI_AS, PartNo int, BinaryData varbinary(max));
INSERT #parts VALUES(N'0',0,0x01),(N'1',0,0x07),(N'DynamicallyUpdated',0,0x02),(N'a',0,0x03),(N'c099c30b-8a08-45b0-be7d-9594366e78a5',0,0x04),(N'c099c30b-8a08-45b0-be7d-9594366e78a5',1,0x05),(N'versions',0,0x06);
DECLARE @id nvarchar(255)=N'c099c30b-8a08-45b0-be7d-9594366e78a5';
SELECT * INTO #bad FROM (
SELECT * FROM #parts WHERE FileName>=N'0' AND FileName<N'DynamicallyUpdated'
UNION ALL SELECT * FROM #parts WHERE FileName>=N'DynamicallyUpdated' AND FileName<@id
UNION ALL SELECT * FROM #parts WHERE FileName>=@id AND FileName<=N'versions') b;
SELECT FileName, PartNo, COUNT(*) copies FROM #bad GROUP BY FileName,PartNo HAVING COUNT(*)>1;
IF (SELECT COUNT(*) FROM #bad WHERE FileName=@id)<>4 THROW 51000,'red control',1;
SELECT * INTO #good FROM #parts WHERE FileName IN (N'0',N'1', N'DynamicallyUpdated',N'a',@id,N'versions');
IF (SELECT COUNT(*) FROM #good)<>7 OR EXISTS(SELECT * FROM #parts EXCEPT SELECT * FROM #good) OR EXISTS(SELECT * FROM #good EXCEPT SELECT * FROM #parts) THROW 51000,'missing, duplicated or changed',1;
SELECT * FROM #good ORDER BY FileName,PartNo;
```

The three ranges duplicated both parts of the UUID. The exact selection
returned seven distinct keys with original bytes. Rust tests require ordered
assembly and refusal for part numbers 0,0 and 0,2.

Run `config export` to fresh folders with `IBCMD_RS_SQL_CONNECTIONS` set to
1, 4 and 8 twice on each published database. Compare relative paths and SHA256
against the same database's single-connection master export. Check the physical
Config inventory before and after by name, PartNo and SHA256.

| Build | One connection | Four connections | Eight connections |
| --- | --- | --- | --- |
| c811e9af8 | 4/4 | 0/4 (expected 1, got 0) | 4/4 |
| Exact selection for mixed names | 4/4 | 4/4 | 4/4 |

All successful outputs matched all 11 files including ConfigDumpInfo.xml,
with B in the form module. All 16 physical Config rows matched each database's
original snapshot. With eight connections the batch is below the slicing
threshold. This control does not imply eight concurrent reads.

## 129 staged rows

From a clean Rust-created database on each side, stage 63 existing CommonModule
descriptors and their 63 bodies plus root, version and versions. Change only
the returned string A to B in each module. One unchanged server function calls
all 63 per poll, reporting an error if any answer differs from the first.
Keep the same client and license protocol as above.

| Apply | ms | Three clients overlap ms | Samples A/A/B | Max gap ms |
| --- | ---: | ---: | --- | ---: |
| Native | 6887 | 9640 | 64/50/16 | 1132 |
| c811e9af8 | 4086 | 8343 | 44/36/15 | 1201 |

No mixed answer observed. Config grew from 134 to 262 rows, ConfigSave went
from 129 to zero. All 127 aliases matched staged bytes, size, attributes
and timestamps. Both Rust exports matched all 63 edited bodies byte for byte.
This exercises an existing limit above 128, without testing the 509 boundary.

Both added the generation marker. Native also collected service information
and built help indexes. Params grew from 23 to 42 with 16 extra .si and two
.ui rows, plus changes to siVersions, DBNamesVersion-DBNames, DBNames,
locale.inf and ibparams.inf. Files gained userVocabulary_ru.bin,
userPostings_ru.bin and userDocs_ru.bin. Rust Params grew to 24 and Files
stayed at three. No equivalence of help/search or service caches is claimed.
