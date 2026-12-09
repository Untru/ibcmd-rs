# SQL Server first empty ExchangePlan evidence

The isolated clean-room scenario declares one Language and one empty
ExchangePlan. The plan has the measured 9-character code and 25-character
description, the descriptor's `ThisNode` and five generated type pairs. The
SQL Server path is qualified on 8.3.27.2214 and 8.5.1.1529. The independent
File path retains its own typed rowversion contract.

The baseline executable (`a093798fa184416a36429669b30c2150a1202b75` accepted
tree `13fc71a01b828e6203778775ac20de4bd416def8`) staged the compact XML on
both targets and refused with `schema/service generation for ExchangePlan
is not implemented`. Complete SQL inventory digests stayed unchanged.

Candidate source `37be20f206471700946bf6b8b28d1f97fca5b616`, tree
`f5e89c11a8623ecd6c3850b8c0957bc0495aac6c`, was built with Rust 1.95.0 using
`cargo build --locked --no-default-features -p ibcmd-rs --bin ibcmd-rs`.
The Windows executable SHA-256 was
`b1779db42ab5c907ddda3b28020ee07169626128e44ac8d28f649b2969bbb71f`.
`cargo test --locked -p ibcmd-config-apply --lib mssql_config_apply::first`
passed 20 tests, including exact emitted SQL for server-assigned rowversion,
File rowversion refusal and ordinary first publication. `cargo fmt --all --
--check`, the physical-adapter policy guard and the strict OpenSpec
validation passed.

| Target | Public SQL Server CLI | Compact readback SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | Create, refused drift, reset, exact import, apply, export, settled repeat | `8bc52196ad3047ca3a7b3b6310f37adcb9f12e09bc11b09006504b1a68b0c927` |
| 8.5.1.1529 | Create, refused drift, reset, exact import, apply, export, settled repeat | `3cba8845d4ff83cf27ca2c1ed27506195ad6694a4d1086bc596c43ef6030591f` |
| 8.3.27.2214, Language only | Create, import, apply, export, settled repeat | `5aae9eeb2810275003d53529dbbbf36eab41eabab387659ea9b34290969ae905` |

All configuration commands used the just-built `ibcmd-rs` by absolute path
with an empty `PATH`. SQL Server had a separate disposable database per
profile and case. The SQL client created and observed the scoped fixture and
verified the actual SQL catalog. The held SQL Server clock uses the database
year offset once. The new current-node reference is fresh. The eight-byte
rowversion is allocated by SQL Server and rebound in the same held
transaction before any commit.

Each applicable result was checked for complete `ConfigSave` payload
promotion, an empty settled stage, the complete nine-column relation and
four ordered indexes, one typed row, and seven owner-qualified service
projections. SQL Server values were also compared with the shared nine
columns from the separately archived larger SQL Server siblings. The File
one-empty archives supply the full logical relation and cache projections.
The SQL Server siblings include additional fields. The compact current SQL
Server results therefore have independent per-field and logical comparisons
for this cohort. Both width refusals preserved the complete held snapshot.
Repeats preserved the full observed SQL state including the node row.

The database, both physical files and each owned temporary scope were
verified absent after every run, including the earlier argument-error
replays. Compact manifests retain exact input and output hashes and cleanup
receipts. The scope is forward first publication. A separate proof is
required for executable post-commit recovery and for a plan with registered
content or a mixed cohort.
