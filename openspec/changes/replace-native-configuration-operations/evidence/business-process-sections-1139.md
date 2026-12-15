# BusinessProcess tabular sections on initial publication (#1139)

The [two EDT controls](https://github.com/Untru/1c-fixtures/blob/6349c5f9f15265e42e123ffb108fc6e1af5c9dd7/tools/coverage/report_trials.py)
are `control-1112-choice` and `1112-choice` in `bootstrap_cases()`. The second
adds an enumeration choice parameter on the Boolean column. On 068a70976
both cases imported but apply refused with "process/task generated type
count differs". The new planner regression reproduced the same refusal.
The six owner pairs and each section's two pairs have different owners.

## Structural controls

Read-only inspection of stored metadata on six test databases covered 41
sections on storage profile 216/80327 and 11 on 217/80501. Exact builds
cannot be inferred from the storage labels. All 52 sections and 156
columns had the registry path process → section → column, with owner slots
0, 2, 4, 6, 8, 10 and section slots 0 and 1. DBNames assigned VT and LineNo
to the section and Fld to its column. The XDTO row type preceded the
process object. These examples have data separators. They support the
common nested-table contract, not an exact independent reference for the
small unseparated schema.

Run `cargo test --locked -p ibcmd-restructure-engine --test bootstrap business_task::business_process_section_`.
The tests check DBNames, nested DBSchema, the physical key, registry
parents, TypeIndex, XDTO and rejection of missing, aliased or unknown
types before publication.

## Disposable database checks

For each project use the target family in Runtime-Version, with EDT
2025.2 XML 2.20 for 8.3.27 or XML 2.21 for 8.5.1. Use ibcmd-rs to
convert the project to the expected XML tree, create a new database
with the EDT import, apply, and export. Compare every file except
ConfigDumpInfo.xml with the exact documented 8.5.1 reader-edition
projection for ConfigurationExtensionCompatibilityMode.

| Profile | File | SQL Server | PostgreSQL |
|---|---:|---:|---:|
| 8.3.27 | 2/2 | 2/2 | 2/2 |
| 8.5.1 | 2/2 | 2/2 | 2/2 |

SQL Server checks included both persisted registry links, the two
TypeIndex pairs, a single binary(1) column, the line number, and a unique
clustered key on the owning process ID and KeyField. All databases
and temporary files were removed.

On separate File copies opened via COM, SystemInfo reported 8.3.27.2214
and 8.5.1.1150. Each runtime read the section and column, wrote two rows
(true, false), read the object back by reference, replaced the rows with
one row (false), and read it back again. Both projects passed on both
builds. A control without sections also passed a write and read on both.
The runtime only exercised application data. No platform configuration
loader or exporter was used.
