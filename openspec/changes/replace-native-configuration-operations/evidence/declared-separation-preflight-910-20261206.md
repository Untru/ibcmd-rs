# #910 — declared separation preflight (2026-12-06)

This increment is a metadata-only validation and refusal boundary, not a
separator writer or runtime isolation implementation. No tenant data,
session values, authentication, access policy, licensing or opaque runtime
state was generated, read or rewritten for this change.

## Historical basis

The previously retained four independent and simultaneous File controls
cover exact profiles 8.3.27.2214 and 8.5.1.1529. Their manifest SHA-256 is
`284d0bfd2fb71b7944bbf00e4abc7c2282157e374693c647acd2e96631387a53`.
Only relation-definition metadata was compared with the prior ordinary
automatic CommonAttribute control. Both profiles have the same census:

| Declaration | Changed definitions | Application relations within changed definitions | Newly introduced history relation |
|---|---:|---:|---:|
| Independent | 30 | 5 | 1 |
| Independent and simultaneous | 20 | 5 | 1 |

These differences cannot be represented by the existing ordinary shared
field allocation alone. The historical SQL separator result was an empty
inventory, not evidence of an installed separator schema. Neither native
executables nor real SQL connections were used for this increment.

## Clean-room tests

- RED: on the old CommonAttribute parser, `cargo test --locked -p ibcmd-restructure-engine --lib common::declared_separation_tests` failed all four regression tests (0/4): unclassified data-separation enum, mode, automatic use, and duplicate owner identity inside counted content. Positive controls passed before each failing assertion.
- GREEN: 4/4 on the corrected parser, with exact enum semantics and counted identity census.
- GREEN: `cargo test --locked -p ibcmd-restructure-engine --test bootstrap common_attributes::`, 5/5. Both profiles exercise independent and simultaneous valid declarations (typed missing-lifecycle refusal) and absent or mismatched ordinary value/use declarations. Active, staged, schema, files and Params inputs are unchanged. Ordinary shared-field controls remain green.
- GREEN: `cargo test --locked -p ibcmd-config-apply --test first_publication first_publication_common_attributes_share_exact_backend_plans`, 1/1. Thirteen compact modes across two profiles and the File, PostgreSQL and MSSQL clock domains. All ordinary supported plans remain equivalent; every separator candidate is refused before a publishable plan.
- OpenSpec strict validation and physical-adapter policy guard pass. Existing policy permissions are preserved byte-for-byte; the new module has one empty path inventory record and no allowance entries.
- The actual own-CLI File test `cargo test --locked -p ibcmd-rs --test integration file_infobase::own_file_initial_declared_separation_refuses_publication_on_both_profiles --no-default-features` passes 1/1. Exact 27/85, independent and simultaneous declaration, XML import / staged CF save-and-load: eight fresh disposable File databases. Each apply is refused twice, sixteen refusals total, with byte-identical target files and backups and unchanged complete configuration snapshots. No native tool in PATH, no session values or runtime separation state.
- The existing ordinary File XML/CF test `file_infobase::own_file_first_common_attribute_publication_xml_and_cf_both_profiles` passes 1/1 (three ordinary modes per exact profile). No ordinary capability regressed.
- `cargo clippy --locked -p ibcmd-schema -p ibcmd-metadata-model -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings` passes. Physical-adapter self-tests pass. `cargo test --locked -p ibcmd-dump --lib data_separation` passes 5/5; `cargo test --locked -p ibcmd-restructure-engine --lib` passes 175 with three preexisting ignored tests.
- Follow-up metadata custody correction: `initial_separation_refuses_ambiguous_parameter_names_and_unclassified_indexing` was RED against the first candidate (a duplicate case-insensitive parameter name still got the typed blocker). The declaration now validates the complete parameter-name/identity census and does not classify indexed separators as measured. The full bootstrap common-attribute suite is GREEN 6/6, including both profiles and the two new negative controls. The initial File and portable receipts above were recorded before this additional refusal-only validation; no backend route or write path changed.
- Independent review identified an early-return identity gap: a declared unrelated child could alias the root descriptor identity. `initial_separation_refuses_child_alias_of_configuration_identity` was RED on the prior code (the malformed declaration still received the typed missing-lifecycle marker). The separation-only preflight now reserves the root and contained module-group identities using the ordinary identity validator before accepting any child identity. This preserves the ordinary non-separating route's existing validation order. GREEN: `cargo test --locked -p ibcmd-restructure-engine --test bootstrap common_attributes::` 7/7, including aliases of both reserved identities on the two profiles; `cargo test --locked -p ibcmd-restructure-engine --lib common::declared_separation_tests` 4/4; scoped all-target Clippy `-D warnings` and unchanged policy baseline pass.

## Remaining obligation

The checked planner cannot publish even a verified declaration until a
complete legitimate typed physical system and service lifecycle is known.
Unsupported declared types, indexed separator fields, conditional metadata
and additional data-separation settings are explicitly outside this preflight's measured
classification. Initial publication and independent backend/operational
proof remain open in #910. Do not count these refusals as successful apply.
