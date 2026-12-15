# Initial predefined characteristic chart records (#1140)

Use [chart_bootstrap_cases()](https://github.com/Untru/1c-fixtures/blob/a07c3f2b33648caff7db0c469f87372b0e32ff2b/tools/coverage/report_trials.py)
with EDT 2025.2, XML 2.20 on 8.3.27 or XML 2.21 on 8.5.1.
Set Runtime-Version in PROJECT.PMF to the target family. Leave both
compatibility settings on 8.3.27.

## Reproduction

On 068a70976 the empty hierarchical control applied. A three-node
String(10) chart failed with an unmeasured auxiliary asset. Charts with
a CatalogRef leaf failed on the declared type before reading the tree.
The first implementation that seeded only the main table gave matching
exports but failed on both File builds when 1C read the first row. The
database name manager could not resolve the initialization state.

## Independent controls

Read-only SQL Server metadata inspection covered 32 nonempty predefined
trees on storage profile 216/80327 and 7 on 217/80501. All 39 owners
also had ChrcSInf under the chart UUID, none of the 28 other owners
did. None of the 1,642 element UUIDs had DBNames slots. Two unseparated
charts provided the state layout, one PDInitialized Boolean, no
indexes, one true row. Those two use DontAutoUpdate, so they establish
the physical layout only. Hierarchical Auto charts with codes provided
679 and 95 matches respectively by PredefinedID, distinct from IDRRef.
These observations do not establish behavior for arbitrary composite
types, data separators or update modes.

A separate File control created a folder and a bounded string item as
application data via COM. On both builds the folder flag was zero and
Type was NULL. The item flag was one, its parent was the folder's
instance reference, and its type was the 01 01 frame with a little-endian
64-bit length and a BOM-prefixed serialized TypeDescription. All
configuration operations used ibcmd-rs.

## Checks

- `cargo test --locked -p ibcmd-metadata-model --lib verified_characteristics_`
- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap characteristic_charts::predefined_string_folders_`
- `cargo test --locked -p ibcmd-config-apply --lib mssql_config_apply::first::tests::characteristic_seed_binds_each_rowversion_to_its_reference`

For each project create an empty disposable database with the EDT import,
apply twice and export. Compare the files to the XML conversion, excluding
ConfigDumpInfo.xml and applying only the #1141 projection of the XML 2.21
extension reader version. The controls contain 0, 3, 3 and 275 records.
Verify references, parents, codes, descriptions, folder flags, types and
stable row versions across both applications. On SQL check the stored
predefined IDs and initialization state. On File independently read all
records through COM and resolve each through its predefined name.

The original control-1118-typed-folders and control-1118-typed-wide are
preserved. They declare a nonhierarchical String(10) chart and contain
folders and CatalogRef leaves. No compatible physical hierarchy can be
published without changing this declaration. Treat them as explicit
refusals and check the File hash or the SQL Config and ConfigSave
preimages rather than counting them as successful round trips. A native
first-application outcome for these contradictory declarations has not
been established.

## Observed results

| Profiles | Successful create, apply, replay, export | Original conflicting inputs refused before publication |
| --- | ---: | ---: |
| File | 8/8 | 4/4 |
| SQL Server | 8/8 | 4/4 |
| PostgreSQL | 8/8 | 4/4 |

Each row covers 8.3.27 and 8.5.1 independently. Each of the 24 positive
runs checked a fresh database. COM on 8.3.27.2214 and 8.5.1.1150 read
all predefined names and parent references on File. On both SQL engines
the stored initialization flag was true for populated charts and the
state relation was absent for the empty control. All 12 refusals retained
the checked preimages. The test databases were removed.

For an independent check of the conflicting inputs, remove only the
predefined subtree from a disposable copy of each EDT project, leaving
the original owner intact. Import and apply with ibcmd-rs. Through COM
create a folder, read it by reference and attempt to set it as the parent
of a new item. Try to assign a TypeDescription for CatalogRef.Probe.
In all four runs the object returned by CreateFolder reported IsFolder
false both before and after saving. Parent assignment failed because
the chart was not hierarchical. The runtime rejected the reference
as outside the declared type. The saved item had an empty parent and
retained String(10). This verifies the runtime constraints independently
of the bootstrap planner.
