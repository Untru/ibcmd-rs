# Direct reference attribute additions — portable planner and File evidence

The native two-profile PostgreSQL field/cache/default cohort is measured in
the immutable raw-field evidence manifest (SHA-256
`51c75758ff61e477d04724c0d0b31de1bbaa4d7d3212dd0a93cd3093422c7810`).
The profile-specific native result is a single `R,0,0,Reference53,3`
entry and an empty 16-byte reference. The corresponding XDTO property
names the target configuration Ref type.

The permanent generated File case initially failed during shared S1
admission at `CovReference`: the old primitive-only mapper rejected the
configuration-generated type. The genuine runtime RED log SHA-256 is
`9e0c972f25fb9c19723edb9f832c95394ec3a5415fddd5d74358ebb28e3d94d7`.

The corrected case applies the measured direct reference through the common
planner, verifies exact `DBSchema` type entry and XDTO property, preserved
old non-version values, Binary(16) all-zero new value, physical index checks,
the original byte-exact backup, closed stage and byte-identical repeat.
It exercises both a self-reference and a separately declared catalog target
on 8.3.27 and 8.5.1. Two separate inconsistent NamesTables controls per
profile (duplicate type binding and inconsistent table identity) refuse
before publication, preserving the exact original file and previous backup.

| Command | Result | Log SHA-256 |
| --- | --- | --- |
| `cargo test --locked -j1 -p ibcmd-config-apply --lib file_apply::structural::tests::` | 10 passed | `82b65fd367a027006fa1654830af077d1be53ecfb2b7dc44b8d6dd3e0a6dcf05` |
| `cargo test --locked -j1 -p ibcmd-restructure-engine -p ibcmd-config-apply --lib` | 444 passed, 10 existing ignored | `6820461bcb38debd8cd18945640da5932089e00264b09743ffc2fc1425f09c64` |
| `cargo clippy --locked -j1 -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings` | PASS | `59a846b54c6e890001bd6c50bd215c3b2f4386bb6e3acff010b99ca67c05d93a` |
| Physical-adapter policy | PASS | Three exact reviewed-for-integration protocol inventory entries in one new file; all previous baseline records/counts unchanged |

The new file's policy entries govern the measured Catalog/Document target
family, schema-owned generated `Ref` category and field type `R`; none matches
an application object or uses a physical record slot offset. Independent
review and actual PostgreSQL/MSSQL publication, recovery and native comparison
are still required. Composite, new-target-in-the-same-stage, section attribute
and unmeasured target family variants remain open. This evidence does not
complete task 3b2b2 or issue #817.
