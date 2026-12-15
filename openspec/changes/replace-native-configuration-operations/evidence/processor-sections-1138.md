# First publication of DataProcessor sections (#1138)

The ordinary initial planner refused both `control-1118-fill` and `1118-fill`
at the nested metadata check. These projects are in
[bootstrap_cases](https://github.com/Untru/1c-fixtures/blob/6349c5f9f15265e42e123ffb108fc6e1af5c9dd7/tools/coverage/report_trials.py).
The projects have the same empty section, with the second setting an
explicit undefined fill value. Both already pass compilation through CF.

## Controls

The archived [member evidence](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/openspec/changes/replace-native-configuration-operations/evidence/initial-nonpersistent-composed-20261203.md)
contains a processor with an owner attribute and a section with a column.
The two saved File captures on 8.3.27.2214 and 8.5.1.1529 show the attribute
and section under the processor, the column under the section, and two
generated pairs on the section. The empty section is a synthetic regression
case. An independent platform capture of that exact case is unavailable.

The regression suite checks these registry bindings, generated pairs, no
extra application tables, missing and duplicate row identities, and defined
type dependencies in service-only and mixed configurations. Run
`cargo test --locked -p ibcmd-restructure-engine --test bootstrap nonpersistent::data_processor_section`.
The positive case previously failed at the nested metadata guard.
A further test reproduced a missing dependency entry for a defined type.

## Disposable database checks

For each project, set Runtime-Version to the target platform family in
PROJECT.PMF. Convert to XML for the expected tree with the matching
edt-2025.2-xml-2.20 or edt-2025.2-xml-2.21 source profile. Create each
database with the EDT import, apply, then export with ibcmd-rs only.
Compare all files except ConfigDumpInfo.xml, accounting for exactly the
documented 8.5.1 extension reader edition in Configuration.xml.

| Profile | File | SQL Server | PostgreSQL |
|---|---:|---:|---:|
| 8.3.27 | 2/2 | 2/2 | 2/2 |
| 8.5.1 | 2/2 | 2/2 | 2/2 |

All twelve databases were removed. The four SQL Server runs also checked
the persisted registry parent and both TypeIndex pairs against XML.
No new platform reference or baseline was generated.
