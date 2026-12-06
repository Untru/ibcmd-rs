# Generation-id independent review correction — #875

Base `fcd5dcaaa04811850e05672e46ffc13ea1d999b6`, the first #875 candidate.
The earlier generation-id evidence remains historical evidence for that
candidate. Independent review found that the MSSQL header path confirmed
declared part sizes but did not read actual physical lengths of non-required
payloads. The `COUNT_BIG` lock receipt was also discarded. This could certify
a truncated last part or an omitted physical header while still reporting a
generation. The known dynamic-history marker's payload could disappear from
its exact-name read and be interpreted as "no history". A nil root identity
could bind to a fabricated nil-key descriptor in a nonempty inventory.

## Failing first

Against the first candidate with only the new tests:

| Command | Observed RED |
|---|---|
| `cargo test --locked --offline -p ibcmd-dump --lib generation_id_mssql_refuses_` | 0 passed, 3 failed: omitted census row, nil root, truncated non-required physical part each returned a generation |
| `cargo test --locked --offline -p ibcmd-rs --lib generation_id_mssql_ --no-default-features` | 1 passed, 2 failed: catalog did not exclude external/remote archive relations and lock lacked a base-table plan guarantee |

After the physical-census correction, the additional exact-name history
payload omission control was first observed red independently:

`cargo test --locked --offline -p ibcmd-dump --lib generation_id_mssql_refuses_omitted_known_dynamic_history_payload`

The command returned the old generation despite the known history header
and omitted payload (0 passed, 1 failed). No live database was used.

## Corrected read receipt

The dedicated MSSQL session retains its verified transaction and both
base-table locks. The two COUNT_BIG receipts are independent and carried
into a raw, non-overlay `FileName`, `PartNo`, `DataSize`,
`CONVERT(bigint,DATALENGTH(BinaryData))` census for Config and ConfigSave.
Every physical row is counted and has a non-null length. The existing
part ordering, identity and declaration checks are applied before selecting
an effective view, and the checked sum of actual lengths must equal each
logical row's declared DataSize. The same two validated header vectors feed
the shared overlay; there is no second unbound header query or full body
export. A valid incomplete stage may still fall back to the active map,
but a physically corrupt stage is rejected before doing so. Known active
dynamic-history payloads must match their checked header and be completely
decoded before overlay selection. The earlier save/export paths retain
their historical logic; the database versions parser retains the measured
counted/uncounted interpretation, separate from the ordinary CF archive
conversion contract.

The catalog check additionally excludes external and remote archive tables.
`OPTION (EXPAND VIEWS)` on each protected count and raw census avoids the
documented indexed-view substitution that can ignore table-lock hints. No
authorization, permissions, server/security setting or SQL data changes
are introduced. References: Microsoft Learn
[sys.tables](https://learn.microsoft.com/sql/relational-databases/system-catalog-views/sys-tables-transact-sql)
and [Table hints](https://learn.microsoft.com/en-us/sql/t-sql/queries/hints-transact-sql-table).

## Verification of the corrected candidate

| Command | Result |
|---|---|
| `cargo test --locked --offline -p ibcmd-dump --lib generation_id` | 9 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-rs --lib generation_id --no-default-features` | 4 passed, 0 failed |
| Same updated dump test harness, `mssql_dump::config_save:: --test-threads=1` | 12 passed, 0 failed |
| Same updated dump test harness, `mssql_dump::config_dump_info::tests:: --test-threads=1` | 11 passed, 0 failed |
| Same updated dump test harness, `mssql_dump::offline_rows::tests:: --test-threads=1` | 12 passed, 0 failed |
| `cargo clippy --locked --offline -p ibcmd-dump --no-deps --lib -- -D warnings` | passed |
| `cargo fmt --all --check` / `git diff --cached --check` | passed |
| Physical-adapter policy guard | passed, unchanged baseline |
| Strict OpenSpec validation | passed |

The tests include both profile descriptors, correctly sized multipart
non-service data, missing final bytes, NULL octet-length responses, raw
census count mismatches on either relation, physically valid incomplete
stages and markers, selected stage fallback, nil root, correct history and
omitted known history. The lifecycle mock additionally proves that external
or remote archive catalog exclusions refuse before locks, and both distinct
count receipts reach the held reader before a confirmed rollback. These
synthetic tests do not certify live SQL Server query plans or locking.

This correction is a synthetic read and transaction receipt proof, not live
SQL acceptance. It uses only the exact pinned compile-time `Rights.xml`
fragment (1,332 bytes, Git blob `b32193a618153c10b5d339ee83bc74c19d52e5a6`
from fixture commit `e059932b527bc6e7e3f33916a30c225039076588`), generated row
controls and the existing reader tests. No new native tool, platform process,
live database, credential or permission changes were used.
