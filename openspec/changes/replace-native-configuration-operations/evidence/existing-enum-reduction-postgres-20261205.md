# PostgreSQL retained Enum reduction (#817)

Clean code commit `5f63e16bac455d46ec774a3a9f88eda14d2c9c23`, fixture
submodule `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`. All successful live
cases used the sealed own binary (SHA-256
`e51aac1bacc14f159ecc513d5eccfea75d25e36d404fe559a83a304b21653b20`,
embedded commit above, `dirty=false`) and a fresh owned PostgreSQL database.
No native configuration tool was invoked.

## Failing first

`tools/own-enum-order-sql.py --reduction --profile 8.3.27.2214 --execute
--confirm-owned-targets` against the clean pre-change build
`0c9532e9025fff1be5169f85b5a5cfc33ce79333` reached the actual valid staged
reduction and returned `PostgreSQL Enum reduction requires the dependent
reference migration executor and recovery proof`. It proved that the entire
database preimage survived the refusal, then dropped the database and all
one-use source/recovery material. Red run manifest SHA-256
`fcb2003a18fc320f77c9eaa57ad590cdebe7429fbe3fd2f6784cb35b77b1eb3f`.

The test uses two authored enumerations and six constants with simple,
enum/boolean union, and multiple-reference union types. It binds the
physical column and table numbers from the stored DBNames and actual
fixture census. Three constants reference the removed identity, while
the other constants contain a retained value, an unrelated Enum reference,
or an active boolean. The expected migration is specified independently
from the source type and the documented native conversion semantics.

## Live acceptance

| Scenario | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| Populated reduction and reorder | pass | pass |
| Same-count delete/add/reorder with no matching active references | pass | pass |

For the matched case, the candidate verifies the complete canonical source
and ConfigDumpInfo identity census, unchanged DBNames, changed Registry/XDTO,
exact generated reference/ordinal rows, unchanged public catalog definitions,
all application row values, and unchanged physical identities and MVCC
versions of the unaffected control tables. The matched application tables
are copied with their original relations retained in the existing sealed
resident generation. Recovery restores the exact original rows, OIDs,
filenodes, xmin and ctid of every constant table and the original staged
configuration. Both profiles reject an artifact downgrade, reject an active
reference with a non-default inactive scalar before a new recovery artifact
is created, and reject recovery after later committed writes. Reapply and
repeat pass; explicit finalization preserves the later data. In the
no-match case only Enum data and service metadata change: every dependent
table's physical identity and stored record versions remain unchanged even
when there are both removed and new EnumValue identities.

| Scenario | Run manifest SHA-256 | Case receipt SHA-256 |
| --- | --- | --- |
| 27 populated | `e52ecde7402f43a3707e2226bb2ba0c96e1d4d8713d6979005993e0950687739` | `429c3c9ae56bfe1b92df972d34e4e0bfbd60bfe4e55da3015fd558ee376ff33c` |
| 85 populated | `52afaf382f876fcf488b26e7a1f42147de7516836949c3ac8ff96e3c15480841` | `3063c84ce9271caaa01f60857cc8c716ac6c7a9d196dc613736690efc5933191` |
| 27 no-match replacement | `20f4cc17d08780e28fa29bba87172968c94be666ea6f0f3dcc9b9fe0ee7e0780` | `bc581195c257b26d070e3a2958536ae576d1ae418098b6fc7194766feb97e98a` |
| 85 no-match replacement | same combined manifest | `7bacd4dc444c28280e19434892af0ee46222f4551060f0d87f92d47bd6419a51` |

Re-ran the prior additive-membership lifecycle on both exact profiles with
the same sealed candidate. Both passed, including refusal after a later
reference to the added identity and old-format recovery downgrade. The
combined manifest SHA-256 is
`24ebb51032ca84564e29a0018201f33aba324ab35d77f79720ef74b359bd1eaa`; case
receipts `57a7791327c4ef29c4f6e2a854ed7d018e1d2869f698999900610f701cae14d4`
and `bb802468fbab980eb360be9cff15d6fca7ee2b3a8c99e524c5b60446996edbcb`.

## Local gate

`cargo xtask check --base d228b907b`: 4/4 steps passed (format, workspace
clippy, root compilation, 485 config-apply tests, zero failures; 47
pre-existing opt-in ignores). Log SHA-256
`09ff55b7def196635e6d9469dc995ef750c45624c612b0c355c00d03ea9d0b96`.
The physical-adapter policy guard and strict OpenSpec validation passed.
There were no new baseline exceptions.

## Cleanup

All eight PostgreSQL cases (including the first fixture correction and
failing-first product refusal) and the independent SQL Server switch
witness were disposed of and verified absent before proceeding. Their
one-use source/export/recovery trees released 44,145,263 bytes, in addition
to dropped database storage; only compact receipts and logs remain. The
unique build target was inspected for ownership, active processes and
reparse points, then cleaned: 5,866 files, 3.4 GiB logical, and
3,259,359,232 bytes of actual free E: space recovered. The now-empty
temporary directory was removed and the build target verified absent.
Disabling build debug symbols, incremental artifacts and the Node compile
cache reduced the scratch footprint without changing application behavior.
Cleanup receipt SHA-256
`14fa45e3a2ae483d1dd20fe8f0173e8f8d0a7548351992058e9c80eb37d6abf5`.

The shared reduction layout is not limited to constants, but the present
live data fixture specifically proves constant fields and these reference
types. Wider populated catalog/register/tabular-section and uniqueness
controls, identity-bearing table allocation policies, MSSQL reduction,
other mixed structural transitions and independent native same-stage
measurements remain acceptance work. No claim of the complete #817 goal.
