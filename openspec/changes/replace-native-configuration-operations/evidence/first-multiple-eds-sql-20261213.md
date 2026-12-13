# First SQL application of standalone nested sources

The two input profiles, file manifests and independent service snapshots are
identified in the [File measurements](first-multiple-eds-file-20261213.md).
Their service rows are the logical reference. The SQL checks below are live
readbacks on disposable servers. They do not compare SQL storage pages or
a separate platform-generated SQL backup.

Before this change SQL Server failed to resolve a named child and PostgreSQL
refused the multi-owner set. Source export after each refusal still matched
the staged tree. The exact-build first-publication entry points now share
the File planner for virtual relations. PostgreSQL recovery, retained updates
and the generic planner keep their existing restricted scope.

| Server | Profile | XML import | CF load | Service rows on each run |
| --- | --- | ---: | ---: | ---: |
| SQL Server | 8.3.27.2214 | 29/29 | 29/29 | 29/29 |
| PostgreSQL | 8.3.27.2214 | 29/29 | 29/29 | 29/29 |
| SQL Server | 8.5.1.1529 | 29/29 | 29/29 | 29/29 |
| PostgreSQL | 8.5.1.1529 | 29/29 | 29/29 | 29/29 |

With an empty PATH use ibcmd-rs to create a fresh database for each case,
import XML or load the paired CF, apply, export, repeat apply and export again.
Compare the first export with the full fixture inventory and check the newly
generated ConfigDumpInfo.xml separately. Both exported trees, including that
manifest, must then match on repeat.

After each apply the independent SQL readback found 32 Config entries,
empty ConfigSave, 17 matching inflated DBNames/SI payloads and 12 matching
inflated EDB owner payloads. The single empty parameter table had two
non-null ID columns, nullable connection data and one unique index on
the two IDs in order. There was no physical EDBT relation. These checks
and the source comparisons were stable across repeat. All test databases
and temporary trees were removed and their absence was verified.

The offline snapshot test exercises all three planners, the generic and
recovery refusal paths, and a missing child with a regenerated version map.
Run it with the environment described in the File measurements. The
ordinary workspace tests also cover rejection of unknown populations and
the stricter retained-root rules.
