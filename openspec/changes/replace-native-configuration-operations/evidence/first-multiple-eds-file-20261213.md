# First publication of nested File sources

The two independent applied File service snapshots match the manifests
of [the twelve-owner fixture](https://github.com/Untru/1c-fixtures/pull/12)
at bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf. Both contain 12 sources,
8 tables, 4 cubes, 3 dimension tables, one language and the configuration.

| Platform | Applied service snapshot SHA-256 |
| --- | --- |
| 8.3.27.2214 | ef5cf6af4f334a21db18252d99bf4edff294175f0015e73d453b3cf2f48b7b5e |
| 8.5.1.1529 | 2fa204e8c4810a685de63d7ab7160b0758ae489dafdb70763ae53dec4590a1a6 |

For the offline comparison, set IBCMD_TEST_FILE_MULTI_EDS to the directory
with both `<platform>/applied.json` snapshots. Run
`cargo test --locked -p ibcmd-restructure-engine --test bootstrap multiple_eds_file_owners -- --ignored`.
This checks the complete inflated DBNames and SI payloads and all EDB owners.
The snapshots remain outside the repository. The first failure was a missing
child binding. A second run caught a different HelpProps order before the
initial planner applied the established reference-before-global ordering.
Both profiles now reproduce every one of the 29 service rows.

First publication allocates virtual numbers by ascending owner UUID while
NamesTables retains declaration order. XDTO emits tables, dimension tables,
then cubes across owners. These rules reproduce the independently recorded
ordering in 957999f69. Retained graphs keep their own admission checks.

Through the CLI with an empty PATH, each profile was run on fresh File
databases with XML import and paired CF load. After apply all 29 source
files matched per run. The absent reference ConfigDumpInfo.xml was accounted
for separately. An independent read of the 17 DBNames/SI and 12 EDB rows per
database matched the snapshots. Repeat apply and export preserved both the
database bytes and the exported trees in all four runs. No production
infobase or platform executable was used.
