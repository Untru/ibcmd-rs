# Physical part checks before and after import

On the isolated 3.3.5.1 import the initial SQL Server 17.0.1165.4 plan
estimated one expected row for 118,293 parts. After 11 minutes the first
EXCEPT had advanced through 2,228 rows. A nested loop had already visited
128,909,487 clustered index rows. The target database had not yet been
populated. The issue occurs before native apply.

## Synthetic reproduction

On the same engine, in an isolated session create temporary heaps for the
transport and publication tables. Populate one part per unique nvarchar(128)
name (f followed by a decimal counter), 128 bytes of 0x41 per row, part and
kind zero. Use Latin1_General_100_BIN2 for transport and Cyrillic_General_CI_AS
for publication. Fill the production table variable with these keys,
lengths and SHA256 hashes. Compare the SQL generated for the original IF
and the split statements, substituting only the temporary table targets
and using the same inputs. Enable STATISTICS XML. Sum ActualLogicalReads
from the comparison operators excluding table variable population. Times
include loading the expected table and retrieving plan XML, one run per cell.

| Parts | Check | Original reads | Split reads | Original ms | Split ms |
| ---: | --- | ---: | ---: | ---: | ---: |
| 2,500 | Staging | 98,754 | 208 | 10,274 | 188 |
| 2,500 | Published | 103,282 | 283 | 8,243 | 231 |
| 118,293 | Staging | — | 9,725 | — | 3,085 |
| 118,293 | Published | — | 13,795 | — | 5,353 |

The old plan visited up to 3,126,250 rows for 2,500 inputs. The largest
operator count in either split plan equaled the input size. A single
recompiled SELECT CASE with EXISTS still visited 3,126,250 rows in the
published check. The implemented comparisons count each direction of EXCEPT
independently, retaining the separate cardinality check. No forced join
strategy or server settings are required.

For each check, separately delete one row, duplicate one row, change the
first byte without changing length, and replace a missing row by a duplicate
to preserve total count. All eight transactions refused the change with
55192 before consumption or 55193 after publication. A second connection
could update one row after the initial count without a lock hint. With
TABLOCK and HOLDLOCK it hit lock timeout 1222 both after the count and after
the full guard. The original connection could consume the rows, drop the
transport table, check the published image and commit in one transaction.
These controls used disposable synthetic data only.
